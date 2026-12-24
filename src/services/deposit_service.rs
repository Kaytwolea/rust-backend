use uuid::Uuid;

use crate::{
    domain::crypto::{
        CryptoDepositRecord, CryptoDepositWebhookEvent, DepositAddress, RateQuote,
        SupportedCryptoAsset,
    },
    error::{AppError, AppResult},
    providers::ProviderRegistry,
    repo::{crypto_repo::CryptoRepo, user_repo::UserRepo},
};

#[derive(Clone)]
pub struct DepositService {
    users: UserRepo,
    crypto: CryptoRepo,
    providers: ProviderRegistry,
}

impl DepositService {
    pub fn new(users: UserRepo, crypto: CryptoRepo, providers: ProviderRegistry) -> Self {
        Self {
            users,
            crypto,
            providers,
        }
    }

    pub async fn list_supported_assets(&self) -> AppResult<Vec<SupportedCryptoAsset>> {
        self.providers
            .crypto_offramp
            .default()?
            .list_supported_assets()
            .await
    }

    pub async fn quote_to_ngn(
        &self,
        asset: &str,
        network: &str,
        crypto_amount: &str,
    ) -> AppResult<RateQuote> {
        self.providers
            .crypto_offramp
            .default()?
            .quote_to_ngn(asset, network, crypto_amount)
            .await
    }

    pub async fn get_or_create_deposit_address(
        &self,
        user_id: &str,
        asset: &str,
        network: &str,
    ) -> AppResult<DepositAddress> {
        let user = self
            .users
            .find_by_id(user_id)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

        if !user.kyc_verified {
            return Err(AppError::KycRequired(
                "complete BVN verification before generating crypto deposit addresses".to_string(),
            ));
        }

        let asset_u = asset.trim().to_ascii_uppercase();
        let net_u = network.trim().to_ascii_uppercase();

        if let Some(existing) = self
            .crypto
            .find_user_address(user_id, &asset_u, &net_u)
            .await?
        {
            return Ok(existing);
        }

        let generated = self
            .providers
            .crypto_offramp
            .default()?
            .generate_deposit_address(user_id, &asset_u, &net_u)
            .await?;

        self.crypto.save_deposit_address(user_id, &generated).await
    }

    pub async fn list_user_addresses(&self, user_id: &str) -> AppResult<Vec<DepositAddress>> {
        self.crypto.list_user_addresses(user_id).await
    }

    pub async fn list_user_deposits(&self, user_id: &str) -> AppResult<Vec<CryptoDepositRecord>> {
        self.crypto.list_user_deposits(user_id, 50).await
    }

    pub async fn handle_webhook(
        &self,
        signature: &str,
        payload: &[u8],
    ) -> AppResult<(CryptoDepositRecord, bool)> {
        let event = self
            .providers
            .crypto_offramp
            .default()?
            .verify_and_parse_webhook(signature, payload)?;
        self.crypto.settle_crypto_deposit_to_ngn(&event).await
    }

    /// Dev/mock helper: generates a rate quote for a user's deposit address and settles it immediately.
    pub async fn simulate_deposit(
        &self,
        user_id: &str,
        asset: &str,
        network: &str,
        crypto_amount: &str,
        provider_event_id: Option<String>,
    ) -> AppResult<(CryptoDepositRecord, bool)> {
        let addr = self
            .get_or_create_deposit_address(user_id, asset, network)
            .await?;
        let quote = self
            .providers
            .crypto_offramp
            .default()?
            .quote_to_ngn(&addr.asset, &addr.network, crypto_amount)
            .await?;

        let event = CryptoDepositWebhookEvent {
            provider_event_id: provider_event_id
                .unwrap_or_else(|| format!("sim_evt_{}", Uuid::new_v4().simple())),
            deposit_address: addr.address,
            asset: addr.asset,
            network: addr.network,
            crypto_amount: quote.crypto_amount,
            tx_hash: format!("0xsim{}", Uuid::new_v4().simple()),
            rate_ngn_per_unit: quote.rate_ngn_per_unit,
            ngn_amount_kobo: quote.estimated_ngn_kobo,
        };

        self.crypto.settle_crypto_deposit_to_ngn(&event).await
    }
}
