use axum::{
    body::Bytes,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Serialize;

use crate::{
    api::{
        auth_extractor::AuthUser,
        dto::{CreateDepositAddressRequest, QuoteQuery, SimulateDepositRequest},
    },
    domain::crypto::{CryptoDepositRecord, DepositAddress, RateQuote, SupportedCryptoAsset},
    error::{AppError, AppResult},
    AppState,
};

#[derive(Serialize)]
pub struct AssetsResponse {
    pub assets: Vec<SupportedCryptoAsset>,
}

#[derive(Serialize)]
pub struct AddressesResponse {
    pub addresses: Vec<DepositAddress>,
}

#[derive(Serialize)]
pub struct DepositsListResponse {
    pub deposits: Vec<CryptoDepositRecord>,
}

#[derive(Serialize)]
pub struct DepositWebhookResponse {
    pub deposit: CryptoDepositRecord,
    pub idempotent_replay: bool,
}

pub async fn list_assets(State(state): State<AppState>) -> AppResult<Json<AssetsResponse>> {
    let assets = state.deposits.list_supported_assets().await?;
    Ok(Json(AssetsResponse { assets }))
}

pub async fn quote(
    State(state): State<AppState>,
    Query(q): Query<QuoteQuery>,
) -> AppResult<Json<RateQuote>> {
    let quote = state
        .deposits
        .quote_to_ngn(&q.asset, &q.network, &q.amount)
        .await?;
    Ok(Json(quote))
}

pub async fn create_deposit_address(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateDepositAddressRequest>,
) -> AppResult<(StatusCode, Json<DepositAddress>)> {
    let address = state
        .deposits
        .get_or_create_deposit_address(&auth.user_id, &req.asset, &req.network)
        .await?;
    Ok((StatusCode::CREATED, Json(address)))
}

pub async fn list_deposit_addresses(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<AddressesResponse>> {
    let addresses = state.deposits.list_user_addresses(&auth.user_id).await?;
    Ok(Json(AddressesResponse { addresses }))
}

pub async fn list_deposits(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<DepositsListResponse>> {
    let deposits = state.deposits.list_user_deposits(&auth.user_id).await?;
    Ok(Json(DepositsListResponse { deposits }))
}

pub async fn crypto_deposit_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<DepositWebhookResponse>> {
    let signature = headers
        .get("x-webhook-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized("missing x-webhook-signature header".to_string()))?;

    let (deposit, idempotent_replay) = state.deposits.handle_webhook(signature, &body).await?;
    Ok(Json(DepositWebhookResponse {
        deposit,
        idempotent_replay,
    }))
}

pub async fn simulate_deposit(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<SimulateDepositRequest>,
) -> AppResult<Json<DepositWebhookResponse>> {
    if !state.config.allow_dev_endpoints {
        return Err(AppError::Forbidden(
            "dev simulation endpoints are disabled".to_string(),
        ));
    }

    let (deposit, idempotent_replay) = state
        .deposits
        .simulate_deposit(
            &auth.user_id,
            &req.asset,
            &req.network,
            &req.crypto_amount,
            req.provider_event_id,
        )
        .await?;

    Ok(Json(DepositWebhookResponse {
        deposit,
        idempotent_replay,
    }))
}
