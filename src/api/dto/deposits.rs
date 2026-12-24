use serde::{Deserialize, Serialize};

use crate::domain::crypto::{CryptoDepositRecord, DepositAddress, SupportedCryptoAsset};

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

#[derive(Debug, Serialize)]
pub struct AssetsResponse {
    pub assets: Vec<SupportedCryptoAsset>,
}

#[derive(Debug, Serialize)]
pub struct AddressesResponse {
    pub addresses: Vec<DepositAddress>,
}

#[derive(Debug, Serialize)]
pub struct DepositsListResponse {
    pub deposits: Vec<CryptoDepositRecord>,
}

#[derive(Debug, Serialize)]
pub struct DepositWebhookResponse {
    pub deposit: CryptoDepositRecord,
    pub idempotent_replay: bool,
}
