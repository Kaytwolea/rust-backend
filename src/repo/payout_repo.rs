use chrono::Utc;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::{
    domain::{
        money::Kobo,
        payout::{BankPayout, PayoutStatus},
    },
    error::{AppError, AppResult},
    repo::{
        ledger_repo::{post_bank_payout_debit_tx, post_bank_payout_reversal_tx},
        user_repo::parse_ts,
    },
};

pub struct NewPayoutParams<'a> {
    pub user_id: &'a str,
    pub idempotency_key: &'a str,
    pub bank_code: &'a str,
    pub bank_name: &'a str,
    pub account_number: &'a str,
    pub account_name: &'a str,
    pub amount_kobo: i64,
    pub narration: &'a str,
}

#[derive(Clone)]
pub struct PayoutRepo {
    pool: SqlitePool,
}

impl PayoutRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Idempotently creates a bank payout and atomically debits the user's NGN ledger balance.
    /// Returns (payout, already_existed).
    pub async fn create_and_debit(
        &self,
        params: NewPayoutParams<'_>,
    ) -> AppResult<(BankPayout, bool)> {
        let mut tx = self.pool.begin().await?;

        if let Some(existing_row) = sqlx::query(
            r#"
            SELECT id, user_id, idempotency_key, bank_code, bank_name, account_number, account_name,
                   amount_kobo, narration, status, provider_reference, failure_reason,
                   debit_ledger_tx_id, reversal_ledger_tx_id, created_at, updated_at
            FROM bank_payouts
            WHERE idempotency_key = ?
            "#,
        )
        .bind(params.idempotency_key)
        .fetch_optional(&mut *tx)
        .await?
        {
            let existing = parse_payout_row(existing_row)?;
            if existing.user_id != params.user_id {
                return Err(AppError::Conflict(
                    "idempotency_key already used by another user".to_string(),
                ));
            }
            tx.commit().await?;
            return Ok((existing, true));
        }

        let payout_id = Uuid::new_v4().to_string();
        let ledger_idem_key = format!("payout_debit:{}", params.idempotency_key);
        let description = format!(
            "NGN payout to {} ({} - {})",
            params.account_name, params.bank_name, params.account_number
        );

        let debit_tx_id = post_bank_payout_debit_tx(
            &mut tx,
            params.user_id,
            &ledger_idem_key,
            &payout_id,
            &description,
            params.amount_kobo,
        )
        .await?;

        let now = Utc::now();
        let now_str = now.to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO bank_payouts
                (id, user_id, idempotency_key, bank_code, bank_name, account_number, account_name,
                 amount_kobo, narration, status, provider_reference, failure_reason,
                 debit_ledger_tx_id, reversal_ledger_tx_id, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, NULL, ?, NULL, ?, ?)
            "#,
        )
        .bind(&payout_id)
        .bind(params.user_id)
        .bind(params.idempotency_key)
        .bind(params.bank_code)
        .bind(params.bank_name)
        .bind(params.account_number)
        .bind(params.account_name)
        .bind(params.amount_kobo)
        .bind(params.narration)
        .bind(PayoutStatus::Pending.as_str())
        .bind(&debit_tx_id)
        .bind(&now_str)
        .bind(&now_str)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok((
            BankPayout {
                id: payout_id,
                user_id: params.user_id.to_string(),
                idempotency_key: params.idempotency_key.to_string(),
                bank_code: params.bank_code.to_string(),
                bank_name: params.bank_name.to_string(),
                account_number: params.account_number.to_string(),
                account_name: params.account_name.to_string(),
                amount_kobo: params.amount_kobo,
                amount_ngn: Kobo(params.amount_kobo).to_ngn_string(),
                narration: params.narration.to_string(),
                status: PayoutStatus::Pending.as_str().to_string(),
                provider_reference: None,
                failure_reason: None,
                debit_ledger_tx_id: debit_tx_id,
                reversal_ledger_tx_id: None,
                created_at: now,
                updated_at: now,
            },
            false,
        ))
    }

    pub async fn mark_processing(
        &self,
        payout_id: &str,
        provider_reference: &str,
    ) -> AppResult<BankPayout> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE bank_payouts SET status = ?, provider_reference = ?, updated_at = ? WHERE id = ?",
        )
        .bind(PayoutStatus::Processing.as_str())
        .bind(provider_reference)
        .bind(&now)
        .bind(payout_id)
        .execute(&self.pool)
        .await?;

        self.find_by_id(payout_id)
            .await?
            .ok_or_else(|| AppError::NotFound("payout not found".to_string()))
    }

    pub async fn mark_failed_and_reverse_by_id(
        &self,
        payout_id: &str,
        reason: &str,
    ) -> AppResult<BankPayout> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            r#"
            SELECT id, user_id, idempotency_key, bank_code, bank_name, account_number, account_name,
                   amount_kobo, narration, status, provider_reference, failure_reason,
                   debit_ledger_tx_id, reversal_ledger_tx_id, created_at, updated_at
            FROM bank_payouts
            WHERE id = ?
            "#,
        )
        .bind(payout_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("payout not found".to_string()))?;

        let payout = parse_payout_row(row)?;
        if payout.status == PayoutStatus::FailedReversed.as_str() {
            tx.commit().await?;
            return Ok(payout);
        }

        let reversal_idem_key = format!("payout_reversal:{}", payout.id);
        let desc = format!("Reversal of failed NGN payout {}: {reason}", payout.id);
        let reversal_tx_id = post_bank_payout_reversal_tx(
            &mut tx,
            &payout.user_id,
            &reversal_idem_key,
            &payout.id,
            &desc,
            payout.amount_kobo,
        )
        .await?;

        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            UPDATE bank_payouts
            SET status = ?, failure_reason = ?, reversal_ledger_tx_id = ?, updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(PayoutStatus::FailedReversed.as_str())
        .bind(reason)
        .bind(&reversal_tx_id)
        .bind(&now)
        .bind(&payout.id)
        .execute(&mut *tx)
        .await?;

        let updated_row = sqlx::query(
            r#"
            SELECT id, user_id, idempotency_key, bank_code, bank_name, account_number, account_name,
                   amount_kobo, narration, status, provider_reference, failure_reason,
                   debit_ledger_tx_id, reversal_ledger_tx_id, created_at, updated_at
            FROM bank_payouts
            WHERE id = ?
            "#,
        )
        .bind(&payout.id)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        parse_payout_row(updated_row)
    }

    pub async fn settle_by_provider_ref(&self, provider_reference: &str) -> AppResult<BankPayout> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            r#"
            SELECT id, user_id, idempotency_key, bank_code, bank_name, account_number, account_name,
                   amount_kobo, narration, status, provider_reference, failure_reason,
                   debit_ledger_tx_id, reversal_ledger_tx_id, created_at, updated_at
            FROM bank_payouts
            WHERE provider_reference = ?
            "#,
        )
        .bind(provider_reference)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "payout not found for provider_reference: {provider_reference}"
            ))
        })?;

        let payout = parse_payout_row(row)?;
        if payout.status == PayoutStatus::Settled.as_str() {
            tx.commit().await?;
            return Ok(payout);
        }
        if payout.status == PayoutStatus::FailedReversed.as_str() {
            return Err(AppError::Conflict(
                "cannot settle a payout that was already failed and reversed".to_string(),
            ));
        }

        let now = Utc::now().to_rfc3339();
        sqlx::query("UPDATE bank_payouts SET status = ?, updated_at = ? WHERE id = ?")
            .bind(PayoutStatus::Settled.as_str())
            .bind(&now)
            .bind(&payout.id)
            .execute(&mut *tx)
            .await?;

        let updated_row = sqlx::query(
            r#"
            SELECT id, user_id, idempotency_key, bank_code, bank_name, account_number, account_name,
                   amount_kobo, narration, status, provider_reference, failure_reason,
                   debit_ledger_tx_id, reversal_ledger_tx_id, created_at, updated_at
            FROM bank_payouts
            WHERE id = ?
            "#,
        )
        .bind(&payout.id)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        parse_payout_row(updated_row)
    }

    pub async fn fail_and_reverse_by_provider_ref(
        &self,
        provider_reference: &str,
        reason: &str,
    ) -> AppResult<BankPayout> {
        let row = sqlx::query("SELECT id, status FROM bank_payouts WHERE provider_reference = ?")
            .bind(provider_reference)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "payout not found for provider_reference: {provider_reference}"
                ))
            })?;

        let payout_id: String = row.get("id");
        let status: String = row.get("status");
        if status == PayoutStatus::Settled.as_str() {
            return Err(AppError::Conflict(
                "cannot fail a payout that is already settled".to_string(),
            ));
        }

        self.mark_failed_and_reverse_by_id(&payout_id, reason).await
    }

    pub async fn find_by_id(&self, payout_id: &str) -> AppResult<Option<BankPayout>> {
        let row = sqlx::query(
            r#"
            SELECT id, user_id, idempotency_key, bank_code, bank_name, account_number, account_name,
                   amount_kobo, narration, status, provider_reference, failure_reason,
                   debit_ledger_tx_id, reversal_ledger_tx_id, created_at, updated_at
            FROM bank_payouts
            WHERE id = ?
            "#,
        )
        .bind(payout_id)
        .fetch_optional(&self.pool)
        .await?;

        row.map(parse_payout_row).transpose()
    }

    pub async fn list_user_payouts(&self, user_id: &str, limit: i64) -> AppResult<Vec<BankPayout>> {
        let rows = sqlx::query(
            r#"
            SELECT id, user_id, idempotency_key, bank_code, bank_name, account_number, account_name,
                   amount_kobo, narration, status, provider_reference, failure_reason,
                   debit_ledger_tx_id, reversal_ledger_tx_id, created_at, updated_at
            FROM bank_payouts
            WHERE user_id = ?
            ORDER BY created_at DESC
            LIMIT ?
            "#,
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(parse_payout_row).collect()
    }
}

fn parse_payout_row(row: sqlx::sqlite::SqliteRow) -> AppResult<BankPayout> {
    let created_at: String = row.get("created_at");
    let updated_at: String = row.get("updated_at");
    let amount_kobo: i64 = row.get("amount_kobo");
    Ok(BankPayout {
        id: row.get("id"),
        user_id: row.get("user_id"),
        idempotency_key: row.get("idempotency_key"),
        bank_code: row.get("bank_code"),
        bank_name: row.get("bank_name"),
        account_number: row.get("account_number"),
        account_name: row.get("account_name"),
        amount_kobo,
        amount_ngn: Kobo(amount_kobo).to_ngn_string(),
        narration: row.get("narration"),
        status: row.get("status"),
        provider_reference: row.get("provider_reference"),
        failure_reason: row.get("failure_reason"),
        debit_ledger_tx_id: row.get("debit_ledger_tx_id"),
        reversal_ledger_tx_id: row.get("reversal_ledger_tx_id"),
        created_at: parse_ts(&created_at)?,
        updated_at: parse_ts(&updated_at)?,
    })
}
