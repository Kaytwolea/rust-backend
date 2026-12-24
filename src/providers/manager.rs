use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use crate::{
    error::{AppError, AppResult},
    providers::traits::{
        BankPayoutProvider, BvnProvider, CacheProvider, CryptoOffRampProvider, EmailProvider,
        SmsProvider,
    },
};

pub type EmailManager = ProviderManager<dyn EmailProvider>;
pub type SmsManager = ProviderManager<dyn SmsProvider>;
pub type BvnManager = ProviderManager<dyn BvnProvider>;
pub type CryptoOffRampManager = ProviderManager<dyn CryptoOffRampProvider>;
pub type BankPayoutManager = ProviderManager<dyn BankPayoutProvider>;
pub type CacheManager = ProviderManager<dyn CacheProvider>;

/// Thread-safe Laravel-style manager that registers named drivers for one contract.
pub struct ProviderManager<T: ?Sized + Send + Sync> {
    feature: &'static str,
    default_driver: Arc<RwLock<String>>,
    drivers: Arc<RwLock<HashMap<String, Arc<T>>>>,
}

impl<T: ?Sized + Send + Sync> Clone for ProviderManager<T> {
    fn clone(&self) -> Self {
        Self {
            feature: self.feature,
            default_driver: Arc::clone(&self.default_driver),
            drivers: Arc::clone(&self.drivers),
        }
    }
}

impl<T: ?Sized + Send + Sync> ProviderManager<T> {
    pub fn new(feature: &'static str, default_driver: impl Into<String>) -> Self {
        Self {
            feature,
            default_driver: Arc::new(RwLock::new(normalize_driver_name(&default_driver.into()))),
            drivers: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn register(&self, name: impl Into<String>, provider: Arc<T>) {
        let name = normalize_driver_name(&name.into());
        self.drivers
            .write()
            .expect("provider manager lock poisoned")
            .insert(name, provider);
    }

    pub fn default(&self) -> AppResult<Arc<T>> {
        let name = self
            .default_driver
            .read()
            .expect("provider manager lock poisoned")
            .clone();
        self.driver(&name)
    }

    pub fn driver(&self, name: &str) -> AppResult<Arc<T>> {
        let key = normalize_driver_name(name);
        self.drivers
            .read()
            .expect("provider manager lock poisoned")
            .get(&key)
            .cloned()
            .ok_or_else(|| {
                AppError::Validation(format!(
                    "{} driver [{key}] is not registered; available drivers: {}",
                    self.feature,
                    self.available_drivers().join(", ")
                ))
            })
    }

    pub fn available_drivers(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .drivers
            .read()
            .expect("provider manager lock poisoned")
            .keys()
            .cloned()
            .collect();
        names.sort();
        names
    }

    pub fn default_driver_name(&self) -> String {
        self.default_driver
            .read()
            .expect("provider manager lock poisoned")
            .clone()
    }
}

fn normalize_driver_name(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{
        mocks::{MockAltBvnProvider, MockBvnProvider},
        traits::BvnProvider,
    };

    fn bvn_manager(default_driver: &str) -> BvnManager {
        let manager = BvnManager::new("bvn", default_driver);
        manager.register("mock", Arc::new(MockBvnProvider) as Arc<dyn BvnProvider>);
        manager.register(
            "mock_alt",
            Arc::new(MockAltBvnProvider) as Arc<dyn BvnProvider>,
        );
        manager
    }

    #[test]
    fn registers_multiple_named_drivers() {
        let manager = bvn_manager("mock");
        assert_eq!(
            manager.available_drivers(),
            vec!["mock".to_string(), "mock_alt".to_string()]
        );
        assert_eq!(manager.driver("mock").unwrap().driver_name(), "mock");
        assert_eq!(
            manager.driver("mock_alt").unwrap().driver_name(),
            "mock_alt"
        );
    }

    #[test]
    fn default_driver_follows_configured_name() {
        let manager = bvn_manager("mock_alt");
        assert_eq!(manager.default_driver_name(), "mock_alt");
        assert_eq!(manager.default().unwrap().driver_name(), "mock_alt");
    }

    #[tokio::test]
    async fn driver_lookup_uses_requested_implementation() {
        let manager = bvn_manager("mock");
        let mock = manager
            .driver("mock")
            .unwrap()
            .lookup_bvn("22234567891")
            .await
            .unwrap();
        let mock_alt = manager
            .driver("mock_alt")
            .unwrap()
            .lookup_bvn("22234567891")
            .await
            .unwrap();

        assert!(mock.provider_reference.starts_with("mock_bvn_"));
        assert!(mock_alt.provider_reference.starts_with("mock_alt_bvn_"));
        assert_ne!(mock.provider_reference, mock_alt.provider_reference);
    }

    #[test]
    fn unknown_driver_name_is_rejected() {
        let manager = bvn_manager("mock");
        let err = match manager.driver("dojah") {
            Ok(_) => panic!("unknown driver should be rejected"),
            Err(err) => err,
        };
        match err {
            AppError::Validation(message) => {
                assert!(message.contains("bvn driver [dojah] is not registered"));
                assert!(message.contains("mock"));
                assert!(message.contains("mock_alt"));
            }
            other => panic!("expected validation error, got {other:?}"),
        }
    }

    #[test]
    fn missing_default_driver_is_rejected() {
        let manager = bvn_manager("prembly");
        let err = match manager.default() {
            Ok(_) => panic!("unregistered default driver should be rejected"),
            Err(err) => err,
        };
        match err {
            AppError::Validation(message) => {
                assert!(message.contains("bvn driver [prembly] is not registered"));
            }
            other => panic!("expected validation error, got {other:?}"),
        }
    }
}
