use serde::{Deserialize, Serialize};

use crate::domain::payout::{BankInfo, BankPayout};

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
pub struct BanksResponse {
    pub banks: Vec<BankInfo>,
}

#[derive(Debug, Serialize)]
pub struct InitiatePayoutResponse {
    pub payout: BankPayout,
    pub idempotent_replay: bool,
}

#[derive(Debug, Serialize)]
pub struct PayoutsListResponse {
    pub payouts: Vec<BankPayout>,
}
