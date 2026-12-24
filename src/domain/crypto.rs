use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportedCryptoAsset {
    pub asset: String,
    pub network: String,
    pub display_name: String,
    pub min_deposit: String,
    pub rate_ngn_per_unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateQuote {
    pub asset: String,
    pub network: String,
    pub crypto_amount: String,
    pub rate_ngn_per_unit: String,
    pub estimated_ngn_kobo: i64,
    pub estimated_ngn: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepositAddress {
    pub id: String,
    pub user_id: String,
    pub asset: String,
    pub network: String,
    pub address: String,
    pub memo: Option<String>,
    pub provider_reference: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CryptoDepositRecord {
    pub id: String,
    pub user_id: String,
    pub deposit_address_id: String,
    pub provider_event_id: String,
    pub asset: String,
    pub network: String,
    pub crypto_amount: String,
    pub tx_hash: String,
    pub rate_ngn_per_unit: String,
    pub ngn_amount_kobo: i64,
    pub ngn_amount: String,
    pub ledger_transaction_id: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

/// Normalized webhook event produced by a CryptoOffRampProvider after verifying signature.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CryptoDepositWebhookEvent {
    pub provider_event_id: String,
    pub deposit_address: String,
    pub asset: String,
    pub network: String,
    pub crypto_amount: String,
    pub tx_hash: String,
    pub rate_ngn_per_unit: String,
    pub ngn_amount_kobo: i64,
}
