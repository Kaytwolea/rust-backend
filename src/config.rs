use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub jwt_ttl_seconds: i64,
    pub crypto_webhook_secret: String,
    pub payout_webhook_secret: String,
    pub otp_ttl_seconds: i64,
    pub otp_max_attempts: u32,
    pub otp_encryption_key: String,
    pub allow_dev_endpoints: bool,
    pub email_driver: String,
    pub sms_driver: String,
    pub bvn_driver: String,
    pub crypto_driver: String,
    pub payout_driver: String,
    pub cache_driver: String,
    pub redis_url: Option<String>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        Self {
            host: env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: env::var("PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8080),
            database_url: env::var("DATABASE_URL")
                .unwrap_or_else(|_| "sqlite://crypto_ngn.db?mode=rwc".to_string()),
            jwt_secret: env::var("JWT_SECRET")
                .unwrap_or_else(|_| "dev-jwt-secret-change-in-production".to_string()),
            jwt_ttl_seconds: env::var("JWT_TTL_SECONDS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(86_400),
            crypto_webhook_secret: env::var("CRYPTO_WEBHOOK_SECRET")
                .unwrap_or_else(|_| "dev-crypto-webhook-secret".to_string()),
            payout_webhook_secret: env::var("PAYOUT_WEBHOOK_SECRET")
                .ok()
                .unwrap_or_else(|| "dev-payout-webhook-secret".to_string()),
            otp_ttl_seconds: env::var("OTP_TTL_SECONDS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(600),
            otp_max_attempts: env::var("OTP_MAX_ATTEMPTS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(5),
            otp_encryption_key: env::var("OTP_ENCRYPTION_KEY")
                .unwrap_or_else(|_| "dev-otp-encryption-key-change-in-production".to_string()),
            allow_dev_endpoints: env::var("ALLOW_DEV_ENDPOINTS")
                .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
                .unwrap_or(true),
            email_driver: driver_from_env("EMAIL_DRIVER", "mock"),
            sms_driver: driver_from_env("SMS_DRIVER", "mock"),
            bvn_driver: driver_from_env("BVN_DRIVER", "mock"),
            crypto_driver: driver_from_env("CRYPTO_DRIVER", "mock"),
            payout_driver: driver_from_env("PAYOUT_DRIVER", "mock"),
            cache_driver: driver_from_env("CACHE_DRIVER", "memory"),
            redis_url: env::var("REDIS_URL")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
        }
    }

    pub fn for_test() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 0,
            database_url: "sqlite::memory:".to_string(),
            jwt_secret: "test-jwt-secret-very-secure".to_string(),
            jwt_ttl_seconds: 3_600,
            crypto_webhook_secret: "test-crypto-webhook-secret".to_string(),
            payout_webhook_secret: "test-payout-webhook-secret".to_string(),
            otp_ttl_seconds: 600,
            otp_max_attempts: 5,
            otp_encryption_key: "test-otp-encryption-key".to_string(),
            allow_dev_endpoints: true,
            email_driver: "mock".to_string(),
            sms_driver: "mock".to_string(),
            bvn_driver: "mock".to_string(),
            crypto_driver: "mock".to_string(),
            payout_driver: "mock".to_string(),
            cache_driver: "memory".to_string(),
            redis_url: None,
        }
    }
}

fn driver_from_env(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_string())
}
