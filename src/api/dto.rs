use serde::{Deserialize, Serialize};

use crate::domain::user::OtpPurpose;

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub phone: String,
}

#[derive(Debug, Deserialize)]
pub struct VerifyEmailRequest {
    pub email: String,
    pub code: String,
}

#[derive(Debug, Deserialize)]
pub struct VerifyPhoneRequest {
    pub phone: String,
    pub code: String,
}

#[derive(Debug, Deserialize)]
pub struct ResendOtpRequest {
    pub email: Option<String>,
    pub phone: Option<String>,
    pub purpose: OtpPurpose,
}

#[derive(Debug, Deserialize)]
pub struct SubmitBvnRequest {
    pub bvn: String,
}

#[derive(Debug, Deserialize)]
pub struct QuoteQuery {
    pub asset: String,
    pub network: String,
    pub amount: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateDepositAddressRequest {
    pub asset: String,
    pub network: String,
}

#[derive(Debug, Deserialize)]
pub struct SimulateDepositRequest {
    pub asset: String,
    pub network: String,
    pub crypto_amount: String,
    pub provider_event_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ResolveAccountRequest {
    pub bank_code: String,
    pub account_number: String,
}

#[derive(Debug, Deserialize)]
pub struct InitiatePayoutRequest {
    pub idempotency_key: Option<String>,
    pub bank_code: String,
    pub account_number: String,
    pub amount_kobo: i64,
    pub narration: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MessageResponse {
    pub message: String,
}
