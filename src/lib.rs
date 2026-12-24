pub mod api;
pub mod config;
pub mod domain;
pub mod error;
pub mod ids;
pub mod providers;
pub mod repo;
pub mod services;

use sqlx::SqlitePool;

use crate::{
    config::AppConfig,
    error::AppResult,
    providers::ProviderRegistry,
    repo::{
        crypto_repo::CryptoRepo, init_db_pool, ledger_repo::LedgerRepo, payout_repo::PayoutRepo,
        user_repo::UserRepo,
    },
    services::{
        auth_service::AuthService, dashboard_service::DashboardService,
        deposit_service::DepositService, kyc_service::KycService, otp_store::OtpStore,
        payout_service::PayoutService,
    },
};

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub pool: SqlitePool,
    pub providers: ProviderRegistry,
    pub auth: AuthService,
    pub kyc: KycService,
    pub dashboard: DashboardService,
    pub deposits: DepositService,
    pub payouts: PayoutService,
}

impl AppState {
    pub async fn new(config: AppConfig, providers: ProviderRegistry) -> AppResult<Self> {
        let pool = init_db_pool(&config.database_url).await?;
        Ok(Self::from_parts(config, pool, providers))
    }

    pub fn from_parts(config: AppConfig, pool: SqlitePool, providers: ProviderRegistry) -> Self {
        let user_repo = UserRepo::new(pool.clone());
        let ledger_repo = LedgerRepo::new(pool.clone());
        let crypto_repo = CryptoRepo::new(pool.clone());
        let payout_repo = PayoutRepo::new(pool.clone());

        providers
            .cache
            .default()
            .expect("configured cache driver must be registered");
        let otps = OtpStore::new(
            providers.cache.clone(),
            &config.otp_encryption_key,
            config.otp_ttl_seconds,
            config.otp_max_attempts,
        )
        .expect("OTP store configuration must be valid");
        let auth = AuthService::new(config.clone(), user_repo.clone(), providers.clone(), otps);
        let kyc = KycService::new(config.clone(), user_repo.clone(), providers.clone());
        let dashboard = DashboardService::new(user_repo.clone(), ledger_repo, providers.clone());
        let deposits = DepositService::new(user_repo.clone(), crypto_repo, providers.clone());
        let payouts = PayoutService::new(user_repo, payout_repo, providers.clone());

        Self {
            config,
            pool,
            providers,
            auth,
            kyc,
            dashboard,
            deposits,
            payouts,
        }
    }
}

pub use api::build_router;
