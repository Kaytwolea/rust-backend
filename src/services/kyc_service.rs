use crate::{
    config::AppConfig,
    domain::user::KycProfile,
    error::{AppError, AppResult},
    providers::ProviderRegistry,
    repo::user_repo::UserRepo,
    services::auth_service::hash_secret,
};

#[derive(Clone)]
pub struct KycService {
    config: AppConfig,
    users: UserRepo,
    providers: ProviderRegistry,
}

impl KycService {
    pub fn new(config: AppConfig, users: UserRepo, providers: ProviderRegistry) -> Self {
        Self {
            config,
            users,
            providers,
        }
    }

    pub async fn submit_bvn(&self, user_id: &str, bvn: &str) -> AppResult<KycProfile> {
        let user = self
            .users
            .find_by_id(user_id)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

        if !user.email_verified || !user.phone_verified {
            return Err(AppError::Forbidden(
                "email and phone must be verified before submitting BVN".to_string(),
            ));
        }

        let trimmed = bvn.trim();
        let details = self.providers.bvn.default()?.lookup_bvn(trimmed).await?;
        let bvn_hash = hash_secret(&self.config.jwt_secret, trimmed);

        self.users
            .save_kyc_profile(user_id, &bvn_hash, &details)
            .await
    }

    pub async fn get_profile(&self, user_id: &str) -> AppResult<Option<KycProfile>> {
        self.users.get_kyc_profile(user_id).await
    }
}
