use std::time::Duration;

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    domain::user::OtpPurpose,
    error::{AppError, AppResult},
    providers::manager::CacheManager,
};

const NONCE_LEN: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OtpCacheRecord {
    code: String,
    purpose: String,
    target: String,
    attempts: u32,
    expires_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct OtpStore {
    cache: CacheManager,
    key: [u8; 32],
    ttl: Duration,
    max_attempts: u32,
}

impl OtpStore {
    pub fn new(
        cache: CacheManager,
        encryption_key: &str,
        ttl_seconds: i64,
        max_attempts: u32,
    ) -> AppResult<Self> {
        if ttl_seconds <= 0 {
            return Err(AppError::Internal(
                "OTP_TTL_SECONDS must be greater than zero".to_string(),
            ));
        }
        if max_attempts == 0 {
            return Err(AppError::Internal(
                "OTP_MAX_ATTEMPTS must be greater than zero".to_string(),
            ));
        }

        Ok(Self {
            cache,
            key: derive_otp_key(encryption_key),
            ttl: Duration::from_secs(ttl_seconds as u64),
            max_attempts,
        })
    }

    pub fn cache_key(user_id: &str, purpose: OtpPurpose) -> String {
        format!("otp:{user_id}:{}", purpose.as_str())
    }

    pub async fn store(
        &self,
        user_id: &str,
        purpose: OtpPurpose,
        target: &str,
        code: &str,
    ) -> AppResult<()> {
        let record = OtpCacheRecord {
            code: code.to_string(),
            purpose: purpose.as_str().to_string(),
            target: target.to_string(),
            attempts: 0,
            expires_at: Utc::now()
                + ChronoDuration::from_std(self.ttl)
                    .unwrap_or_else(|_| ChronoDuration::seconds(600)),
        };
        self.write_record(user_id, purpose, &record, self.ttl).await
    }

    pub async fn verify_and_consume(
        &self,
        user_id: &str,
        purpose: OtpPurpose,
        code: &str,
    ) -> AppResult<()> {
        let cache = self.cache.default()?;
        let key = Self::cache_key(user_id, purpose);
        let encrypted = cache.get(&key).await?.ok_or_else(|| {
            AppError::Validation("no active OTP found; please request a new code".to_string())
        })?;

        let mut record = self.decrypt_record(&encrypted)?;
        if Utc::now() > record.expires_at {
            cache.delete(&key).await?;
            return Err(AppError::Validation("OTP code has expired".to_string()));
        }
        if record.attempts >= self.max_attempts {
            cache.delete(&key).await?;
            return Err(AppError::Validation(
                "too many invalid OTP attempts; please request a new code".to_string(),
            ));
        }

        if record.code != code {
            record.attempts += 1;
            if record.attempts >= self.max_attempts {
                cache.delete(&key).await?;
                return Err(AppError::Validation(
                    "too many invalid OTP attempts; please request a new code".to_string(),
                ));
            }

            let remaining = remaining_ttl(record.expires_at)?;
            self.write_record(user_id, purpose, &record, remaining)
                .await?;
            return Err(AppError::Validation("invalid OTP code".to_string()));
        }

        cache.delete(&key).await?;
        Ok(())
    }

    async fn write_record(
        &self,
        user_id: &str,
        purpose: OtpPurpose,
        record: &OtpCacheRecord,
        ttl: Duration,
    ) -> AppResult<()> {
        let plaintext = serde_json::to_vec(record)
            .map_err(|e| AppError::Internal(format!("failed to serialize OTP record: {e}")))?;
        let encrypted = encrypt_otp(&self.key, &plaintext)?;
        self.cache
            .default()?
            .set_with_ttl(&Self::cache_key(user_id, purpose), encrypted, ttl)
            .await
    }

    fn decrypt_record(&self, encrypted: &[u8]) -> AppResult<OtpCacheRecord> {
        let plaintext = decrypt_otp(&self.key, encrypted)?;
        serde_json::from_slice(&plaintext)
            .map_err(|e| AppError::Internal(format!("failed to decode OTP record: {e}")))
    }
}

pub fn derive_otp_key(secret: &str) -> [u8; 32] {
    if secret.len() == 64 {
        if let Ok(bytes) = hex::decode(secret) {
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return key;
            }
        }
    }

    let digest = Sha256::digest(secret.as_bytes());
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    key
}

fn encrypt_otp(key: &[u8; 32], plaintext: &[u8]) -> AppResult<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| AppError::Internal(format!("invalid OTP encryption key: {e}")))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| AppError::Internal(format!("failed to encrypt OTP: {e}")))?;

    let mut packed = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    packed.extend_from_slice(&nonce_bytes);
    packed.extend_from_slice(&ciphertext);
    Ok(packed)
}

fn decrypt_otp(key: &[u8; 32], packed: &[u8]) -> AppResult<Vec<u8>> {
    if packed.len() <= NONCE_LEN {
        return Err(AppError::Internal(
            "encrypted OTP payload is truncated".to_string(),
        ));
    }
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| AppError::Internal(format!("invalid OTP encryption key: {e}")))?;
    let (nonce_bytes, ciphertext) = packed.split_at(NONCE_LEN);
    cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| AppError::Internal("failed to decrypt OTP payload".to_string()))
}

fn remaining_ttl(expires_at: DateTime<Utc>) -> AppResult<Duration> {
    let remaining = expires_at - Utc::now();
    remaining
        .to_std()
        .map_err(|_| AppError::Validation("OTP code has expired".to_string()))
        .and_then(|ttl| {
            if ttl.is_zero() {
                Err(AppError::Validation("OTP code has expired".to_string()))
            } else {
                Ok(ttl)
            }
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::providers::{cache::InMemoryCacheProvider, traits::CacheProvider};

    fn test_store(ttl_seconds: i64) -> (OtpStore, CacheManager) {
        let cache = CacheManager::new("cache", "memory");
        cache.register(
            "memory",
            Arc::new(InMemoryCacheProvider::new()) as Arc<dyn CacheProvider>,
        );
        let store =
            OtpStore::new(cache.clone(), "test-otp-encryption-key", ttl_seconds, 5).unwrap();
        (store, cache)
    }

    #[tokio::test]
    async fn otp_is_stored_encrypted_not_as_plaintext() {
        let (store, cache) = test_store(600);
        let user_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let code = "238473";

        store
            .store(
                user_id,
                OtpPurpose::EmailVerification,
                "user@example.com",
                code,
            )
            .await
            .unwrap();

        let raw = cache
            .default()
            .unwrap()
            .get(&OtpStore::cache_key(user_id, OtpPurpose::EmailVerification))
            .await
            .unwrap()
            .expect("encrypted OTP should be present");

        assert_ne!(raw, code.as_bytes());
        assert!(
            !raw.windows(code.len())
                .any(|window| window == code.as_bytes()),
            "ciphertext must not contain the plaintext OTP"
        );
        assert!(raw.len() > NONCE_LEN);
    }

    #[tokio::test]
    async fn otp_expires_after_ttl() {
        let (store, cache) = test_store(1);
        let user_id = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

        store
            .store(
                user_id,
                OtpPurpose::PhoneVerification,
                "+2348012345678",
                "697323",
            )
            .await
            .unwrap();

        tokio::time::sleep(Duration::from_millis(1100)).await;

        let err = store
            .verify_and_consume(user_id, OtpPurpose::PhoneVerification, "697323")
            .await
            .unwrap_err();
        match err {
            AppError::Validation(message) => {
                assert!(message.contains("no active OTP found") || message.contains("expired"));
            }
            other => panic!("expected validation error, got {other:?}"),
        }
        assert!(cache
            .default()
            .unwrap()
            .get(&OtpStore::cache_key(user_id, OtpPurpose::PhoneVerification))
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn otp_is_deleted_after_successful_verification() {
        let (store, cache) = test_store(600);
        let user_id = "cccccccccccccccccccccccccccccccc";
        let key = OtpStore::cache_key(user_id, OtpPurpose::EmailVerification);

        store
            .store(
                user_id,
                OtpPurpose::EmailVerification,
                "user@example.com",
                "111222",
            )
            .await
            .unwrap();
        assert!(cache.default().unwrap().get(&key).await.unwrap().is_some());

        store
            .verify_and_consume(user_id, OtpPurpose::EmailVerification, "111222")
            .await
            .unwrap();

        assert!(cache.default().unwrap().get(&key).await.unwrap().is_none());
    }
}
