use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        crypto::{CryptoDepositWebhookEvent, RateQuote, SupportedCryptoAsset},
        payout::{BankInfo, BankPayoutWebhookEvent, ResolvedBankAccount},
    },
    error::AppResult,
};

#[async_trait]
pub trait EmailProvider: Send + Sync {
    fn driver_name(&self) -> &'static str;
    async fn send_otp_email(&self, to_email: &str, code: &str) -> AppResult<()>;
}

#[async_trait]
pub trait SmsProvider: Send + Sync {
    fn driver_name(&self) -> &'static str;
    async fn send_otp_sms(&self, to_phone: &str, code: &str) -> AppResult<()>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BvnDetails {
    pub bvn_last4: String,
    pub first_name: String,
    pub last_name: String,
    pub middle_name: Option<String>,
    pub date_of_birth: String,
    pub phone_number: String,
    pub gender: String,
    pub provider_reference: String,
}

#[async_trait]
pub trait BvnProvider: Send + Sync {
    fn driver_name(&self) -> &'static str;
    async fn lookup_bvn(&self, bvn: &str) -> AppResult<BvnDetails>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedDepositAddress {
    pub asset: String,
    pub network: String,
    pub address: String,
    pub memo: Option<String>,
    pub provider_reference: String,
}

#[async_trait]
pub trait CryptoOffRampProvider: Send + Sync {
    fn driver_name(&self) -> &'static str;

    async fn list_supported_assets(&self) -> AppResult<Vec<SupportedCryptoAsset>>;

    async fn generate_deposit_address(
        &self,
        user_id: &str,
        asset: &str,
        network: &str,
    ) -> AppResult<GeneratedDepositAddress>;

    async fn quote_to_ngn(
        &self,
        asset: &str,
        network: &str,
        crypto_amount: &str,
    ) -> AppResult<RateQuote>;

    fn verify_and_parse_webhook(
        &self,
        signature: &str,
        payload: &[u8],
    ) -> AppResult<CryptoDepositWebhookEvent>;
}

#[derive(Debug, Clone)]
pub struct BankTransferRequest {
    pub idempotency_key: String,
    pub bank_code: String,
    pub account_number: String,
    pub account_name: String,
    pub amount_kobo: i64,
    pub narration: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankTransferInitiated {
    pub provider_reference: String,
    pub status: String,
}

#[async_trait]
pub trait BankPayoutProvider: Send + Sync {
    fn driver_name(&self) -> &'static str;

    async fn list_banks(&self) -> AppResult<Vec<BankInfo>>;

    async fn resolve_account(
        &self,
        bank_code: &str,
        account_number: &str,
    ) -> AppResult<ResolvedBankAccount>;

    async fn initiate_transfer(
        &self,
        request: BankTransferRequest,
    ) -> AppResult<BankTransferInitiated>;

    fn verify_and_parse_webhook(
        &self,
        signature: &str,
        payload: &[u8],
    ) -> AppResult<BankPayoutWebhookEvent>;
}

#[async_trait]
pub trait CacheProvider: Send + Sync {
    fn driver_name(&self) -> &'static str;
    async fn get(&self, key: &str) -> AppResult<Option<Vec<u8>>>;
    async fn set_with_ttl(&self, key: &str, value: Vec<u8>, ttl: Duration) -> AppResult<()>;
    async fn delete(&self, key: &str) -> AppResult<()>;
}
