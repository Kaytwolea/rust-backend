pub mod crypto_repo;
pub mod ledger_repo;
pub mod payout_repo;
pub mod user_repo;

use std::str::FromStr;

use chrono::Utc;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
    SqlitePool,
};

use crate::{
    domain::ledger::{SYS_BANK_PAYOUT_CLEARING, SYS_CRYPTO_OFFRAMP_CLEARING},
    error::{AppError, AppResult},
};

pub async fn init_db_pool(database_url: &str) -> AppResult<SqlitePool> {
    let is_memory = database_url.contains(":memory:");

    let mut options = SqliteConnectOptions::from_str(database_url)
        .map_err(|e| AppError::Internal(format!("invalid DATABASE_URL: {e}")))?
        .foreign_keys(true)
        .create_if_missing(true);

    if !is_memory {
        options = options.journal_mode(SqliteJournalMode::Wal);
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(if is_memory { 1 } else { 10 })
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| AppError::Internal(format!("failed to run migrations: {e}")))?;

    seed_system_accounts(&pool).await?;
    Ok(pool)
}

async fn seed_system_accounts(pool: &SqlitePool) -> AppResult<()> {
    let now = Utc::now().to_rfc3339();
    for account_id in [SYS_CRYPTO_OFFRAMP_CLEARING, SYS_BANK_PAYOUT_CLEARING] {
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO ledger_accounts
                (id, user_id, account_type, currency, balance_kobo, created_at, updated_at)
            VALUES (?, NULL, 'system_clearing', 'NGN', 0, ?, ?)
            "#,
        )
        .bind(account_id)
        .bind(&now)
        .bind(&now)
        .execute(pool)
        .await?;
    }
    Ok(())
}
