use chrono::Utc;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::{
    domain::{
        crypto::{CryptoDepositRecord, CryptoDepositWebhookEvent, DepositAddress},
        money::Kobo,
    },
    error::{AppError, AppResult},
    providers::traits::GeneratedDepositAddress,
    repo::{ledger_repo::post_crypto_deposit_credit_tx, user_repo::parse_ts},
};

#[derive(Clone)]
pub struct CryptoRepo {
    pool: SqlitePool,
}

impl CryptoRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn find_user_address(
        &self,
        user_id: &str,
        asset: &str,
        network: &str,
    ) -> AppResult<Option<DepositAddress>> {
        let row = sqlx::query(
            r#"
            SELECT id, user_id, asset, network, address, memo, provider_reference, created_at
            FROM crypto_deposit_addresses
            WHERE user_id = ? AND asset = ? AND network = ?
            "#,
        )
        .bind(user_id)
        .bind(asset)
        .bind(network)
        .fetch_optional(&self.pool)
        .await?;

        row.map(parse_address_row).transpose()
    }

    pub async fn save_deposit_address(
        &self,
        user_id: &str,
        generated: &GeneratedDepositAddress,
    ) -> AppResult<DepositAddress> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let id = Uuid::new_v4().to_string();

        sqlx::query(
            r#"
            INSERT INTO crypto_deposit_addresses
                (id, user_id, asset, network, address, memo, provider_reference, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&id)
        .bind(user_id)
        .bind(&generated.asset)
        .bind(&generated.network)
        .bind(&generated.address)
        .bind(&generated.memo)
        .bind(&generated.provider_reference)
        .bind(&now_str)
        .execute(&self.pool)
        .await?;

        Ok(DepositAddress {
            id,
            user_id: user_id.to_string(),
            asset: generated.asset.clone(),
            network: generated.network.clone(),
            address: generated.address.clone(),
            memo: generated.memo.clone(),
            provider_reference: generated.provider_reference.clone(),
            created_at: now,
        })
    }

    pub async fn list_user_addresses(&self, user_id: &str) -> AppResult<Vec<DepositAddress>> {
        let rows = sqlx::query(
            r#"
            SELECT id, user_id, asset, network, address, memo, provider_reference, created_at
            FROM crypto_deposit_addresses
            WHERE user_id = ?
            ORDER BY created_at DESC
            "#,
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(parse_address_row).collect()
    }

    pub async fn list_user_deposits(
        &self,
        user_id: &str,
        limit: i64,
    ) -> AppResult<Vec<CryptoDepositRecord>> {
        let rows = sqlx::query(
            r#"
            SELECT id, user_id, deposit_address_id, provider_event_id, asset, network, crypto_amount,
                   tx_hash, rate_ngn_per_unit, ngn_amount_kobo, ledger_transaction_id, status, created_at
            FROM crypto_deposits
            WHERE user_id = ?
            ORDER BY created_at DESC
            LIMIT ?
            "#,
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(parse_deposit_row).collect()
    }

    /// Idempotently records an incoming crypto deposit and immediately credits NGN in the double-entry ledger.
    /// Returns (record, already_processed).
    pub async fn settle_crypto_deposit_to_ngn(
        &self,
        event: &CryptoDepositWebhookEvent,
    ) -> AppResult<(CryptoDepositRecord, bool)> {
        let mut tx = self.pool.begin().await?;

        if let Some(existing_row) = sqlx::query(
            r#"
            SELECT id, user_id, deposit_address_id, provider_event_id, asset, network, crypto_amount,
                   tx_hash, rate_ngn_per_unit, ngn_amount_kobo, ledger_transaction_id, status, created_at
            FROM crypto_deposits
            WHERE provider_event_id = ?
            "#,
        )
        .bind(&event.provider_event_id)
        .fetch_optional(&mut *tx)
        .await?
        {
            tx.commit().await?;
            return Ok((parse_deposit_row(existing_row)?, true));
        }

        let addr_row = sqlx::query(
            r#"
            SELECT id, user_id, asset, network
            FROM crypto_deposit_addresses
            WHERE address = ?
            "#,
        )
        .bind(&event.deposit_address)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "unknown deposit address: {}",
                event.deposit_address
            ))
        })?;

        let deposit_address_id: String = addr_row.get("id");
        let user_id: String = addr_row.get("user_id");
        let expected_asset: String = addr_row.get("asset");
        let expected_network: String = addr_row.get("network");

        if !expected_asset.eq_ignore_ascii_case(&event.asset)
            || !expected_network.eq_ignore_ascii_case(&event.network)
        {
            return Err(AppError::Validation(format!(
                "deposit asset/network mismatch: expected {expected_asset}/{expected_network}"
            )));
        }

        let idempotency_key = format!("crypto_deposit:{}", event.provider_event_id);
        let description = format!(
            "Instant conversion of {} {} ({}) to NGN at {} NGN/{}",
            event.crypto_amount, event.asset, event.network, event.rate_ngn_per_unit, event.asset
        );

        let ledger_tx_id = post_crypto_deposit_credit_tx(
            &mut tx,
            &user_id,
            &idempotency_key,
            &event.tx_hash,
            &description,
            event.ngn_amount_kobo,
        )
        .await?;

        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let deposit_id = Uuid::new_v4().to_string();

        sqlx::query(
            r#"
            INSERT INTO crypto_deposits
                (id, user_id, deposit_address_id, provider_event_id, asset, network, crypto_amount,
                 tx_hash, rate_ngn_per_unit, ngn_amount_kobo, ledger_transaction_id, status, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'converted_and_credited', ?)
            "#,
        )
        .bind(&deposit_id)
        .bind(&user_id)
        .bind(&deposit_address_id)
        .bind(&event.provider_event_id)
        .bind(&expected_asset)
        .bind(&expected_network)
        .bind(&event.crypto_amount)
        .bind(&event.tx_hash)
        .bind(&event.rate_ngn_per_unit)
        .bind(event.ngn_amount_kobo)
        .bind(&ledger_tx_id)
        .bind(&now_str)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok((
            CryptoDepositRecord {
                id: deposit_id,
                user_id,
                deposit_address_id,
                provider_event_id: event.provider_event_id.clone(),
                asset: expected_asset,
                network: expected_network,
                crypto_amount: event.crypto_amount.clone(),
                tx_hash: event.tx_hash.clone(),
                rate_ngn_per_unit: event.rate_ngn_per_unit.clone(),
                ngn_amount_kobo: event.ngn_amount_kobo,
                ngn_amount: Kobo(event.ngn_amount_kobo).to_ngn_string(),
                ledger_transaction_id: ledger_tx_id,
                status: "converted_and_credited".to_string(),
                created_at: now,
            },
            false,
        ))
    }
}

fn parse_address_row(row: sqlx::sqlite::SqliteRow) -> AppResult<DepositAddress> {
    let created_at: String = row.get("created_at");
    Ok(DepositAddress {
        id: row.get("id"),
        user_id: row.get("user_id"),
        asset: row.get("asset"),
        network: row.get("network"),
        address: row.get("address"),
        memo: row.get("memo"),
        provider_reference: row.get("provider_reference"),
        created_at: parse_ts(&created_at)?,
    })
}

fn parse_deposit_row(row: sqlx::sqlite::SqliteRow) -> AppResult<CryptoDepositRecord> {
    let created_at: String = row.get("created_at");
    let ngn_amount_kobo: i64 = row.get("ngn_amount_kobo");
    Ok(CryptoDepositRecord {
        id: row.get("id"),
        user_id: row.get("user_id"),
        deposit_address_id: row.get("deposit_address_id"),
        provider_event_id: row.get("provider_event_id"),
        asset: row.get("asset"),
        network: row.get("network"),
        crypto_amount: row.get("crypto_amount"),
        tx_hash: row.get("tx_hash"),
        rate_ngn_per_unit: row.get("rate_ngn_per_unit"),
        ngn_amount_kobo,
        ngn_amount: Kobo(ngn_amount_kobo).to_ngn_string(),
        ledger_transaction_id: row.get("ledger_transaction_id"),
        status: row.get("status"),
        created_at: parse_ts(&created_at)?,
    })
}
