pub mod cache;
pub mod manager;
pub mod mocks;
pub mod traits;

use std::sync::Arc;

use crate::{
    config::AppConfig,
    providers::{
        cache::{InMemoryCacheProvider, RedisCacheProvider},
        mocks::{
            MockAltBvnProvider, MockBankPayoutProvider, MockBvnProvider, MockCryptoOffRampProvider,
            MockEmailProvider, MockNotificationStore, MockSmsProvider,
        },
        traits::{
            BankPayoutProvider, BvnProvider, CacheProvider, CryptoOffRampProvider, EmailProvider,
            SmsProvider,
        },
    },
};

pub use manager::{
    BankPayoutManager, BvnManager, CacheManager, CryptoOffRampManager, EmailManager,
    ProviderManager, SmsManager,
};

/// Dependency injection container for all external service providers.
/// Each feature is a manager that can hold multiple named drivers behind one contract.
#[derive(Clone)]
pub struct ProviderRegistry {
    pub email: EmailManager,
    pub sms: SmsManager,
    pub bvn: BvnManager,
    pub crypto_offramp: CryptoOffRampManager,
    pub bank_payout: BankPayoutManager,
    pub cache: CacheManager,
    pub mock_notifications: Option<MockNotificationStore>,
}

impl ProviderRegistry {
    pub async fn mocked(config: &AppConfig) -> crate::error::AppResult<Self> {
        let notifications = MockNotificationStore::default();

        let email = EmailManager::new("email", &config.email_driver);
        email.register(
            "mock",
            Arc::new(MockEmailProvider::new(notifications.clone())) as Arc<dyn EmailProvider>,
        );

        let sms = SmsManager::new("sms", &config.sms_driver);
        sms.register(
            "mock",
            Arc::new(MockSmsProvider::new(notifications.clone())) as Arc<dyn SmsProvider>,
        );

        let bvn = BvnManager::new("bvn", &config.bvn_driver);
        bvn.register("mock", Arc::new(MockBvnProvider) as Arc<dyn BvnProvider>);
        bvn.register(
            "mock_alt",
            Arc::new(MockAltBvnProvider) as Arc<dyn BvnProvider>,
        );

        let crypto_offramp = CryptoOffRampManager::new("crypto", &config.crypto_driver);
        crypto_offramp.register(
            "mock",
            Arc::new(MockCryptoOffRampProvider::new(
                config.crypto_webhook_secret.clone(),
            )) as Arc<dyn CryptoOffRampProvider>,
        );

        let bank_payout = BankPayoutManager::new("payout", &config.payout_driver);
        bank_payout.register(
            "mock",
            Arc::new(MockBankPayoutProvider::new(
                config.payout_webhook_secret.clone(),
            )) as Arc<dyn BankPayoutProvider>,
        );

        let cache = CacheManager::new("cache", &config.cache_driver);
        cache.register(
            "memory",
            Arc::new(InMemoryCacheProvider::new()) as Arc<dyn CacheProvider>,
        );

        let should_register_redis =
            config.cache_driver == "redis" || config.redis_url.as_ref().is_some();
        if should_register_redis {
            let redis_url = config.redis_url.as_deref().ok_or_else(|| {
                crate::error::AppError::Internal(
                    "CACHE_DRIVER=redis requires REDIS_URL".to_string(),
                )
            })?;
            cache.register(
                "redis",
                Arc::new(RedisCacheProvider::connect(redis_url).await?) as Arc<dyn CacheProvider>,
            );
        }

        Ok(Self {
            email,
            sms,
            bvn,
            crypto_offramp,
            bank_payout,
            cache,
            mock_notifications: Some(notifications),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;

    #[tokio::test]
    async fn registry_registers_mock_and_mock_alt_bvn_drivers() {
        let config = AppConfig::for_test();
        let registry = ProviderRegistry::mocked(&config).await.unwrap();

        assert_eq!(
            registry.bvn.available_drivers(),
            vec!["mock".to_string(), "mock_alt".to_string()]
        );
        assert_eq!(registry.bvn.default().unwrap().driver_name(), "mock");
        assert_eq!(
            registry.bvn.driver("mock_alt").unwrap().driver_name(),
            "mock_alt"
        );
    }

    #[tokio::test]
    async fn registry_switches_default_bvn_driver_from_config() {
        let mut config = AppConfig::for_test();
        config.bvn_driver = "mock_alt".to_string();
        let registry = ProviderRegistry::mocked(&config).await.unwrap();

        assert_eq!(registry.bvn.default_driver_name(), "mock_alt");
        assert_eq!(registry.bvn.default().unwrap().driver_name(), "mock_alt");
        assert_eq!(registry.bvn.driver("mock").unwrap().driver_name(), "mock");
    }

    #[tokio::test]
    async fn registry_bvn_drivers_return_distinct_references() {
        let config = AppConfig::for_test();
        let registry = ProviderRegistry::mocked(&config).await.unwrap();

        let mock = registry
            .bvn
            .driver("mock")
            .unwrap()
            .lookup_bvn("22234567891")
            .await
            .unwrap();
        let mock_alt = registry
            .bvn
            .driver("mock_alt")
            .unwrap()
            .lookup_bvn("22234567891")
            .await
            .unwrap();

        assert!(mock.provider_reference.starts_with("mock_bvn_"));
        assert!(mock_alt.provider_reference.starts_with("mock_alt_bvn_"));
    }

    #[tokio::test]
    async fn registry_rejects_unknown_driver_names() {
        let config = AppConfig::for_test();
        let registry = ProviderRegistry::mocked(&config).await.unwrap();
        let err = match registry.email.driver("ses") {
            Ok(_) => panic!("unknown driver should be rejected"),
            Err(err) => err,
        };
        match err {
            AppError::Validation(message) => {
                assert!(message.contains("email driver [ses] is not registered"));
            }
            other => panic!("expected validation error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn registry_keeps_memory_cache_without_redis() {
        let config = AppConfig::for_test();
        let registry = ProviderRegistry::mocked(&config).await.unwrap();
        assert_eq!(
            registry.cache.available_drivers(),
            vec!["memory".to_string()]
        );
        assert_eq!(registry.cache.default().unwrap().driver_name(), "memory");
    }
}
