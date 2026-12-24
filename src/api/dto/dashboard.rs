use serde::Serialize;

use crate::domain::{
    crypto::SupportedCryptoAsset,
    ledger::LedgerEntryView,
    user::{KycProfile, User},
};

#[derive(Debug, Clone, Serialize)]
pub struct DashboardView {
    pub user: User,
    pub kyc_profile: Option<KycProfile>,
    pub ngn_balance_kobo: i64,
    pub ngn_balance: String,
    pub crypto_custody_policy: &'static str,
    pub supported_crypto_assets: Vec<SupportedCryptoAsset>,
    pub recent_transactions: Vec<LedgerEntryView>,
}
