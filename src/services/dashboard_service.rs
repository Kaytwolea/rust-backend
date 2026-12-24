use serde::Serialize;

use crate::{
    domain::{
        crypto::SupportedCryptoAsset,
        ledger::LedgerEntryView,
        money::Kobo,
        user::{KycProfile, User},
    },
    error::{AppError, AppResult},
    providers::ProviderRegistry,
    repo::{ledger_repo::LedgerRepo, user_repo::UserRepo},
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

#[derive(Clone)]
pub struct DashboardService {
    users: UserRepo,
    ledger: LedgerRepo,
    providers: ProviderRegistry,
}

impl DashboardService {
    pub fn new(users: UserRepo, ledger: LedgerRepo, providers: ProviderRegistry) -> Self {
        Self {
            users,
            ledger,
            providers,
        }
    }

    pub async fn get_dashboard(&self, user_id: &str) -> AppResult<DashboardView> {
        let user = self
            .users
            .find_by_id(user_id)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

        let kyc_profile = self.users.get_kyc_profile(user_id).await?;
        let balance_kobo = self.ledger.get_user_balance_kobo(user_id).await?;
        let supported_crypto_assets = self
            .providers
            .crypto_offramp
            .default()?
            .list_supported_assets()
            .await?;
        let recent_transactions = self.ledger.list_user_entries(user_id, 20).await?;

        Ok(DashboardView {
            user,
            kyc_profile,
            ngn_balance_kobo: balance_kobo,
            ngn_balance: Kobo(balance_kobo).to_ngn_string(),
            crypto_custody_policy: "zero_custody_instant_ngn_conversion",
            supported_crypto_assets,
            recent_transactions,
        })
    }
}
