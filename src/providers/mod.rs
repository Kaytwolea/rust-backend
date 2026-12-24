pub mod mocks;
pub mod traits;

use std::sync::Arc;

use crate::{
    config::AppConfig,
    providers::{
        mocks::{
            MockBankPayoutProvider, MockBvnProvider, MockCryptoOffRampProvider, MockEmailProvider,
            MockNotificationStore, MockSmsProvider,
        },
        traits::{
            BankPayoutProvider, BvnProvider, CryptoOffRampProvider, EmailProvider, SmsProvider,
        },
    },
};

/// Dependency injection container for all external service providers.
/// Swap any field with a production implementation without changing core business logic.
#[derive(Clone)]
pub struct ProviderRegistry {
    pub email: Arc<dyn EmailProvider>,
    pub sms: Arc<dyn SmsProvider>,
    pub bvn: Arc<dyn BvnProvider>,
    pub crypto_offramp: Arc<dyn CryptoOffRampProvider>,
    pub bank_payout: Arc<dyn BankPayoutProvider>,
    pub mock_notifications: Option<MockNotificationStore>,
}

impl ProviderRegistry {
    pub fn mocked(config: &AppConfig) -> Self {
        let notifications = MockNotificationStore::default();
        Self {
            email: Arc::new(MockEmailProvider::new(notifications.clone())),
            sms: Arc::new(MockSmsProvider::new(notifications.clone())),
            bvn: Arc::new(MockBvnProvider),
            crypto_offramp: Arc::new(MockCryptoOffRampProvider::new(
                config.crypto_webhook_secret.clone(),
            )),
            bank_payout: Arc::new(MockBankPayoutProvider::new(
                config.payout_webhook_secret.clone(),
            )),
            mock_notifications: Some(notifications),
        }
    }
}
