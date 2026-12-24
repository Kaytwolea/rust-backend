use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Serialize;

use crate::{
    api::{
        auth_extractor::AuthUser,
        dto::{InitiatePayoutRequest, ResolveAccountRequest},
    },
    domain::payout::{BankInfo, BankPayout, ResolvedBankAccount},
    error::{AppError, AppResult},
    AppState,
};

#[derive(Serialize)]
pub struct BanksResponse {
    pub banks: Vec<BankInfo>,
}

#[derive(Serialize)]
pub struct InitiatePayoutResponse {
    pub payout: BankPayout,
    pub idempotent_replay: bool,
}

#[derive(Serialize)]
pub struct PayoutsListResponse {
    pub payouts: Vec<BankPayout>,
}

pub async fn list_banks(State(state): State<AppState>) -> AppResult<Json<BanksResponse>> {
    let banks = state.payouts.list_banks().await?;
    Ok(Json(BanksResponse { banks }))
}

pub async fn resolve_account(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<ResolveAccountRequest>,
) -> AppResult<Json<ResolvedBankAccount>> {
    let resolved = state
        .payouts
        .resolve_account(&req.bank_code, &req.account_number)
        .await?;
    Ok(Json(resolved))
}

pub async fn initiate_payout(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(req): Json<InitiatePayoutRequest>,
) -> AppResult<(StatusCode, Json<InitiatePayoutResponse>)> {
    let header_idem = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let idempotency_key = header_idem.or(req.idempotency_key).ok_or_else(|| {
        AppError::Validation(
            "provide an Idempotency-Key header or idempotency_key field".to_string(),
        )
    })?;

    let (payout, idempotent_replay) = state
        .payouts
        .initiate_payout(
            &auth.user_id,
            &idempotency_key,
            &req.bank_code,
            &req.account_number,
            req.amount_kobo,
            req.narration,
        )
        .await?;

    let status = if idempotent_replay {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };

    Ok((
        status,
        Json(InitiatePayoutResponse {
            payout,
            idempotent_replay,
        }),
    ))
}

pub async fn list_payouts(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<PayoutsListResponse>> {
    let payouts = state.payouts.list_user_payouts(&auth.user_id).await?;
    Ok(Json(PayoutsListResponse { payouts }))
}

pub async fn get_payout(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(payout_id): Path<String>,
) -> AppResult<Json<BankPayout>> {
    let payout = state.payouts.get_payout(&auth.user_id, &payout_id).await?;
    Ok(Json(payout))
}

pub async fn bank_payout_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<BankPayout>> {
    let signature = headers
        .get("x-webhook-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized("missing x-webhook-signature header".to_string()))?;

    let payout = state.payouts.handle_webhook(signature, &body).await?;
    Ok(Json(payout))
}
