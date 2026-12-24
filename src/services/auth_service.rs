use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    config::AppConfig,
    domain::user::{OtpPurpose, User},
    error::{AppError, AppResult},
    providers::ProviderRegistry,
    repo::user_repo::UserRepo,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: String,
    pub email: String,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyOtpResult {
    pub user: User,
    pub access_token: Option<String>,
}

#[derive(Clone)]
pub struct AuthService {
    config: AppConfig,
    users: UserRepo,
    providers: ProviderRegistry,
}

impl AuthService {
    pub fn new(config: AppConfig, users: UserRepo, providers: ProviderRegistry) -> Self {
        Self {
            config,
            users,
            providers,
        }
    }

    pub async fn register(&self, email: &str, phone: &str) -> AppResult<User> {
        let email = normalize_email(email)?;
        let phone = normalize_phone(phone)?;

        let user = self.users.create_user(&email, &phone).await?;

        self.send_otp(&user, OtpPurpose::EmailVerification).await?;
        self.send_otp(&user, OtpPurpose::PhoneVerification).await?;

        Ok(user)
    }

    pub async fn verify_email(&self, email: &str, code: &str) -> AppResult<VerifyOtpResult> {
        let email = normalize_email(email)?;
        let user = self
            .users
            .find_by_email(&email)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

        let code_hash = hash_secret(&self.config.jwt_secret, code.trim());
        let updated = self
            .users
            .verify_and_consume_otp(&user.id, OtpPurpose::EmailVerification, &code_hash)
            .await?;

        let (user, access_token) = self.maybe_issue_login(&updated).await?;

        Ok(VerifyOtpResult { user, access_token })
    }

    pub async fn verify_phone(&self, phone: &str, code: &str) -> AppResult<VerifyOtpResult> {
        let phone = normalize_phone(phone)?;
        let user = self
            .users
            .find_by_phone(&phone)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

        let code_hash = hash_secret(&self.config.jwt_secret, code.trim());
        let updated = self
            .users
            .verify_and_consume_otp(&user.id, OtpPurpose::PhoneVerification, &code_hash)
            .await?;

        let (user, access_token) = self.maybe_issue_login(&updated).await?;

        Ok(VerifyOtpResult { user, access_token })
    }

    pub async fn resend_otp(
        &self,
        email: Option<&str>,
        phone: Option<&str>,
        purpose: OtpPurpose,
    ) -> AppResult<()> {
        let user = match purpose {
            OtpPurpose::EmailVerification => {
                let e = normalize_email(email.ok_or_else(|| {
                    AppError::Validation("email is required for email_verification".to_string())
                })?)?;
                self.users.find_by_email(&e).await?
            }
            OtpPurpose::PhoneVerification => {
                let p = normalize_phone(phone.ok_or_else(|| {
                    AppError::Validation("phone is required for phone_verification".to_string())
                })?)?;
                self.users.find_by_phone(&p).await?
            }
        }
        .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

        self.send_otp(&user, purpose).await
    }

    async fn maybe_issue_login(&self, user: &User) -> AppResult<(User, Option<String>)> {
        if user.email_verified && user.phone_verified {
            let logged_in = self.users.mark_last_login(&user.id).await?;
            let token = self.issue_jwt(&logged_in)?;
            Ok((logged_in, Some(token)))
        } else {
            Ok((user.clone(), None))
        }
    }

    pub fn issue_jwt(&self, user: &User) -> AppResult<String> {
        let now = Utc::now().timestamp();
        let claims = JwtClaims {
            sub: user.id.clone(),
            email: user.email.clone(),
            iat: now,
            exp: now + self.config.jwt_ttl_seconds,
        };
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(self.config.jwt_secret.as_bytes()),
        )
        .map_err(|e| AppError::Internal(format!("failed to sign JWT: {e}")))
    }

    pub fn verify_jwt(&self, token: &str) -> AppResult<JwtClaims> {
        let data = decode::<JwtClaims>(
            token,
            &DecodingKey::from_secret(self.config.jwt_secret.as_bytes()),
            &Validation::default(),
        )
        .map_err(|_| AppError::Unauthorized("invalid or expired access token".to_string()))?;
        Ok(data.claims)
    }

    async fn send_otp(&self, user: &User, purpose: OtpPurpose) -> AppResult<()> {
        let code = generate_6_digit_otp();
        let code_hash = hash_secret(&self.config.jwt_secret, &code);
        let expires_at = Utc::now() + Duration::seconds(self.config.otp_ttl_seconds);

        match purpose {
            OtpPurpose::EmailVerification => {
                self.users
                    .store_otp(&user.id, purpose, &user.email, &code_hash, expires_at)
                    .await?;
                self.providers
                    .email
                    .default()?
                    .send_otp_email(&user.email, &code)
                    .await?;
            }
            OtpPurpose::PhoneVerification => {
                self.users
                    .store_otp(&user.id, purpose, &user.phone, &code_hash, expires_at)
                    .await?;
                self.providers
                    .sms
                    .default()?
                    .send_otp_sms(&user.phone, &code)
                    .await?;
            }
        }
        Ok(())
    }
}

fn generate_6_digit_otp() -> String {
    let mut rng = rand::thread_rng();
    let n: u32 = rng.gen_range(100_000..=999_999);
    n.to_string()
}

pub(crate) fn hash_secret(pepper: &str, value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(pepper.as_bytes());
    hasher.update(b":");
    hasher.update(value.as_bytes());
    hex::encode(hasher.finalize())
}

fn normalize_email(raw: &str) -> AppResult<String> {
    let email = raw.trim().to_ascii_lowercase();
    if email.len() < 5 || !email.contains('@') || !email.contains('.') {
        return Err(AppError::Validation("invalid email address".to_string()));
    }
    Ok(email)
}

fn normalize_phone(raw: &str) -> AppResult<String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    if cleaned.len() < 10 || cleaned.len() > 16 {
        return Err(AppError::Validation(
            "invalid phone number (expected 10-16 characters, e.g. +2348012345678)".to_string(),
        ));
    }
    Ok(cleaned)
}
