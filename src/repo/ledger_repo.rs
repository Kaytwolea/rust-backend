use chrono::Utc;
use sqlx::{Row, Sqlite, SqlitePool, Transaction};

use crate::{
    domain::{
        ledger::{
            LedgerEntryView, LedgerTxType, SYS_BANK_PAYOUT_CLEARING, SYS_CRYPTO_OFFRAMP_CLEARING,
        },
        money::Kobo,
    },
    error::{AppError, AppResult},
    ids::new_id,
    repo::user_repo::parse_ts,
};

#[derive(Clone)]
pub struct LedgerRepo {
    pool: SqlitePool,
}

impl LedgerRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn get_user_balance_kobo(&self, user_id: &str) -> AppResult<i64> {
        let row = sqlx::query(
            "SELECT balance_kobo FROM ledger_accounts WHERE user_id = ? AND account_type = 'user_ngn'",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("user NGN ledger account not found".to_string()))?;

        Ok(row.get("balance_kobo"))
    }

    pub async fn list_user_entries(
        &self,
        user_id: &str,
        limit: i64,
    ) -> AppResult<Vec<LedgerEntryView>> {
        let rows = sqlx::query(
            r#"
            SELECT
                e.id AS entry_id,
                e.transaction_id,
                t.tx_type,
                e.direction,
                e.amount_kobo,
                t.reference,
                t.description,
                e.created_at
            FROM ledger_entries e
            INNER JOIN ledger_transactions t ON t.id = e.transaction_id
            INNER JOIN ledger_accounts a ON a.id = e.account_id
            WHERE a.user_id = ? AND a.account_type = 'user_ngn'
            ORDER BY e.created_at DESC
            LIMIT ?
            "#,
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|r| {
                let amount_kobo: i64 = r.get("amount_kobo");
                let created_at: String = r.get("created_at");
                Ok(LedgerEntryView {
                    entry_id: r.get("entry_id"),
                    transaction_id: r.get("transaction_id"),
                    tx_type: r.get("tx_type"),
                    direction: r.get("direction"),
                    amount_kobo,
                    amount_ngn: Kobo(amount_kobo).to_ngn_string(),
                    reference: r.get("reference"),
                    description: r.get("description"),
                    created_at: parse_ts(&created_at)?,
                })
            })
            .collect()
    }
}

async fn user_ngn_account_id(tx: &mut Transaction<'_, Sqlite>, user_id: &str) -> AppResult<String> {
    sqlx::query_scalar(
        "SELECT id FROM ledger_accounts WHERE user_id = ? AND account_type = 'user_ngn'",
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("user NGN ledger account not found".to_string()))
}

/// Posts a balanced double-entry credit to a user's NGN account from the crypto off-ramp clearing account.
pub(crate) async fn post_crypto_deposit_credit_tx(
    tx: &mut Transaction<'_, Sqlite>,
    user_id: &str,
    idempotency_key: &str,
    reference: &str,
    description: &str,
    amount_kobo: i64,
) -> AppResult<String> {
    if amount_kobo <= 0 {
        return Err(AppError::Validation(
            "credit amount_kobo must be greater than zero".to_string(),
        ));
    }

    let user_acct = user_ngn_account_id(tx, user_id).await?;
    let now = Utc::now().to_rfc3339();
    let tx_id = new_id();

    insert_ledger_tx(
        tx,
        &tx_id,
        idempotency_key,
        LedgerTxType::CryptoDepositCredit,
        reference,
        description,
        &now,
    )
    .await?;

    insert_entry(
        tx,
        &tx_id,
        SYS_CRYPTO_OFFRAMP_CLEARING,
        "debit",
        amount_kobo,
        &now,
    )
    .await?;
    insert_entry(tx, &tx_id, &user_acct, "credit", amount_kobo, &now).await?;

    sqlx::query(
        "UPDATE ledger_accounts SET balance_kobo = balance_kobo - ?, updated_at = ? WHERE id = ?",
    )
    .bind(amount_kobo)
    .bind(&now)
    .bind(SYS_CRYPTO_OFFRAMP_CLEARING)
    .execute(&mut **tx)
    .await?;

    let updated = sqlx::query(
        "UPDATE ledger_accounts SET balance_kobo = balance_kobo + ?, updated_at = ? WHERE id = ?",
    )
    .bind(amount_kobo)
    .bind(&now)
    .bind(&user_acct)
    .execute(&mut **tx)
    .await?;

    if updated.rows_affected() != 1 {
        return Err(AppError::NotFound(
            "user NGN ledger account not found".to_string(),
        ));
    }

    Ok(tx_id)
}

/// Atomically debits a user's NGN account for a bank payout (guarding against insufficient funds)
/// and credits the bank payout clearing account.
pub(crate) async fn post_bank_payout_debit_tx(
    tx: &mut Transaction<'_, Sqlite>,
    user_id: &str,
    idempotency_key: &str,
    reference: &str,
    description: &str,
    amount_kobo: i64,
) -> AppResult<String> {
    if amount_kobo <= 0 {
        return Err(AppError::Validation(
            "payout amount_kobo must be greater than zero".to_string(),
        ));
    }

    let user_acct = user_ngn_account_id(tx, user_id).await?;
    let now = Utc::now().to_rfc3339();
    let tx_id = new_id();

    let updated = sqlx::query(
        "UPDATE ledger_accounts SET balance_kobo = balance_kobo - ?, updated_at = ? WHERE id = ? AND balance_kobo >= ?",
    )
    .bind(amount_kobo)
    .bind(&now)
    .bind(&user_acct)
    .bind(amount_kobo)
    .execute(&mut **tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::InsufficientFunds(
            "insufficient NGN balance for this payout".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE ledger_accounts SET balance_kobo = balance_kobo + ?, updated_at = ? WHERE id = ?",
    )
    .bind(amount_kobo)
    .bind(&now)
    .bind(SYS_BANK_PAYOUT_CLEARING)
    .execute(&mut **tx)
    .await?;

    insert_ledger_tx(
        tx,
        &tx_id,
        idempotency_key,
        LedgerTxType::BankPayoutDebit,
        reference,
        description,
        &now,
    )
    .await?;

    insert_entry(tx, &tx_id, &user_acct, "debit", amount_kobo, &now).await?;
    insert_entry(
        tx,
        &tx_id,
        SYS_BANK_PAYOUT_CLEARING,
        "credit",
        amount_kobo,
        &now,
    )
    .await?;

    Ok(tx_id)
}

/// Reverses a failed bank payout by debiting the bank payout clearing account and crediting the user.
pub(crate) async fn post_bank_payout_reversal_tx(
    tx: &mut Transaction<'_, Sqlite>,
    user_id: &str,
    idempotency_key: &str,
    reference: &str,
    description: &str,
    amount_kobo: i64,
) -> AppResult<String> {
    let user_acct = user_ngn_account_id(tx, user_id).await?;
    let now = Utc::now().to_rfc3339();
    let tx_id = new_id();

    insert_ledger_tx(
        tx,
        &tx_id,
        idempotency_key,
        LedgerTxType::BankPayoutReversal,
        reference,
        description,
        &now,
    )
    .await?;

    insert_entry(
        tx,
        &tx_id,
        SYS_BANK_PAYOUT_CLEARING,
        "debit",
        amount_kobo,
        &now,
    )
    .await?;
    insert_entry(tx, &tx_id, &user_acct, "credit", amount_kobo, &now).await?;

    sqlx::query(
        "UPDATE ledger_accounts SET balance_kobo = balance_kobo - ?, updated_at = ? WHERE id = ?",
    )
    .bind(amount_kobo)
    .bind(&now)
    .bind(SYS_BANK_PAYOUT_CLEARING)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "UPDATE ledger_accounts SET balance_kobo = balance_kobo + ?, updated_at = ? WHERE id = ?",
    )
    .bind(amount_kobo)
    .bind(&now)
    .bind(&user_acct)
    .execute(&mut **tx)
    .await?;

    Ok(tx_id)
}

async fn insert_ledger_tx(
    tx: &mut Transaction<'_, Sqlite>,
    tx_id: &str,
    idempotency_key: &str,
    tx_type: LedgerTxType,
    reference: &str,
    description: &str,
    created_at: &str,
) -> AppResult<()> {
    sqlx::query(
        r#"
        INSERT INTO ledger_transactions (id, idempotency_key, tx_type, reference, description, created_at)
        VALUES (?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(tx_id)
    .bind(idempotency_key)
    .bind(tx_type.as_str())
    .bind(reference)
    .bind(description)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insert_entry(
    tx: &mut Transaction<'_, Sqlite>,
    tx_id: &str,
    account_id: &str,
    direction: &str,
    amount_kobo: i64,
    created_at: &str,
) -> AppResult<()> {
    sqlx::query(
        r#"
        INSERT INTO ledger_entries (id, transaction_id, account_id, direction, amount_kobo, created_at)
        VALUES (?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(new_id())
    .bind(tx_id)
    .bind(account_id)
    .bind(direction)
    .bind(amount_kobo)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
