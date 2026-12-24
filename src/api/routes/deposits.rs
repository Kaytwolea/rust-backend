use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};

use crate::{
    api::{
        auth_extractor::AuthUser,
        dto::deposits::{
            AddressesResponse, AssetsResponse, CreateDepositAddressRequest, DepositWebhookResponse,
            DepositsListResponse, QuoteQuery, SimulateDepositRequest,
        },
        extract::{ApiJson, ApiQuery},
        response::{created, ok, ApiResponse},
        validation::{validate_non_empty, FieldErrors},
    },
    domain::crypto::{DepositAddress, RateQuote},
    error::{AppError, AppResult},
    AppState,
};

pub async fn list_assets(
    State(state): State<AppState>,
) -> AppResult<Json<ApiResponse<AssetsResponse>>> {
    let assets = state.deposits.list_supported_assets().await?;
    Ok(ok(
        "Supported crypto assets retrieved",
        AssetsResponse { assets },
    ))
}

pub async fn quote(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<QuoteQuery>,
) -> AppResult<Json<ApiResponse<RateQuote>>> {
    let mut errors = FieldErrors::new();
    if let Err(message) = validate_non_empty("asset", &q.asset) {
        errors.add("asset", message);
    }
    if let Err(message) = validate_non_empty("network", &q.network) {
        errors.add("network", message);
    }
    if let Err(message) = validate_non_empty("amount", &q.amount) {
        errors.add("amount", message);
    }
    if !errors.is_empty() {
        return Err(errors.into_error());
    }

    let quote = state
        .deposits
        .quote_to_ngn(&q.asset, &q.network, &q.amount)
        .await?;
    Ok(ok("Conversion quote generated", quote))
}

pub async fn create_deposit_address(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(req): ApiJson<CreateDepositAddressRequest>,
) -> AppResult<(StatusCode, Json<ApiResponse<DepositAddress>>)> {
    let mut errors = FieldErrors::new();
    if let Err(message) = validate_non_empty("asset", &req.asset) {
        errors.add("asset", message);
    }
    if let Err(message) = validate_non_empty("network", &req.network) {
        errors.add("network", message);
    }
    if !errors.is_empty() {
        return Err(errors.into_error());
    }

    let address = state
        .deposits
        .get_or_create_deposit_address(&auth.user_id, &req.asset, &req.network)
        .await?;
    Ok(created("Deposit address ready", address))
}

pub async fn list_deposit_addresses(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<ApiResponse<AddressesResponse>>> {
    let addresses = state.deposits.list_user_addresses(&auth.user_id).await?;
    Ok(ok(
        "Deposit addresses retrieved",
        AddressesResponse { addresses },
    ))
}

pub async fn list_deposits(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<ApiResponse<DepositsListResponse>>> {
    let deposits = state.deposits.list_user_deposits(&auth.user_id).await?;
    Ok(ok("Deposits retrieved", DepositsListResponse { deposits }))
}

pub async fn crypto_deposit_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<ApiResponse<DepositWebhookResponse>>> {
    let signature = headers
        .get("x-webhook-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized("missing x-webhook-signature header".to_string()))?;

    let (deposit, idempotent_replay) = state.deposits.handle_webhook(signature, &body).await?;
    Ok(ok(
        if idempotent_replay {
            "Crypto deposit already processed"
        } else {
            "Crypto deposit converted and credited"
        },
        DepositWebhookResponse {
            deposit,
            idempotent_replay,
        },
    ))
}

pub async fn simulate_deposit(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(req): ApiJson<SimulateDepositRequest>,
) -> AppResult<Json<ApiResponse<DepositWebhookResponse>>> {
    if !state.config.allow_dev_endpoints {
        return Err(AppError::Forbidden(
            "dev simulation endpoints are disabled".to_string(),
        ));
    }

    let mut errors = FieldErrors::new();
    if let Err(message) = validate_non_empty("asset", &req.asset) {
        errors.add("asset", message);
    }
    if let Err(message) = validate_non_empty("network", &req.network) {
        errors.add("network", message);
    }
    if let Err(message) = validate_non_empty("crypto_amount", &req.crypto_amount) {
        errors.add("crypto_amount", message);
    }
    if !errors.is_empty() {
        return Err(errors.into_error());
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

    Ok(ok(
        "Simulated crypto deposit converted and credited",
        DepositWebhookResponse {
            deposit,
            idempotent_replay,
        },
    ))
}
