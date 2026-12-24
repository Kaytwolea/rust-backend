use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};

use crate::{
    api::{
        auth_extractor::AuthUser,
        dto::payouts::{
            BanksResponse, InitiatePayoutRequest, InitiatePayoutResponse, PayoutsListResponse,
            ResolveAccountRequest,
        },
        extract::ApiJson,
        response::{ok, with_status, ApiResponse},
        validation::{
            validate_account_number, validate_amount_kobo, validate_bank_code, FieldErrors,
        },
    },
    domain::payout::{BankPayout, ResolvedBankAccount},
    error::{AppError, AppResult},
    AppState,
};

pub async fn list_banks(
    State(state): State<AppState>,
) -> AppResult<Json<ApiResponse<BanksResponse>>> {
    let banks = state.payouts.list_banks().await?;
    Ok(ok("Banks retrieved", BanksResponse { banks }))
}

pub async fn resolve_account(
    State(state): State<AppState>,
    _auth: AuthUser,
    ApiJson(req): ApiJson<ResolveAccountRequest>,
) -> AppResult<Json<ApiResponse<ResolvedBankAccount>>> {
    let mut errors = FieldErrors::new();
    let bank_code = match validate_bank_code(&req.bank_code) {
        Ok(value) => Some(value),
        Err(message) => {
            errors.add("bank_code", message);
            None
        }
    };
    let account_number = match validate_account_number(&req.account_number) {
        Ok(value) => Some(value),
        Err(message) => {
            errors.add("account_number", message);
            None
        }
    };
    let (Some(bank_code), Some(account_number)) = (bank_code, account_number) else {
        return Err(errors.into_error());
    };

    let resolved = state
        .payouts
        .resolve_account(&bank_code, &account_number)
        .await?;
    Ok(ok("Bank account resolved", resolved))
}

pub async fn initiate_payout(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    ApiJson(req): ApiJson<InitiatePayoutRequest>,
) -> AppResult<(StatusCode, Json<ApiResponse<InitiatePayoutResponse>>)> {
    let mut errors = FieldErrors::new();
    if let Err(message) = validate_bank_code(&req.bank_code) {
        errors.add("bank_code", message);
    }
    if let Err(message) = validate_account_number(&req.account_number) {
        errors.add("account_number", message);
    }
    if let Err(message) = validate_amount_kobo(req.amount_kobo) {
        errors.add("amount_kobo", message);
    }
    if !errors.is_empty() {
        return Err(errors.into_error());
    }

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
    let message = if idempotent_replay {
        "Payout already initiated"
    } else {
        "Payout initiated"
    };

    Ok(with_status(
        status,
        message,
        InitiatePayoutResponse {
            payout,
            idempotent_replay,
        },
    ))
}

pub async fn list_payouts(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<ApiResponse<PayoutsListResponse>>> {
    let payouts = state.payouts.list_user_payouts(&auth.user_id).await?;
    Ok(ok("Payouts retrieved", PayoutsListResponse { payouts }))
}

pub async fn get_payout(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(payout_id): Path<String>,
) -> AppResult<Json<ApiResponse<BankPayout>>> {
    let payout = state.payouts.get_payout(&auth.user_id, &payout_id).await?;
    Ok(ok("Payout retrieved", payout))
}

pub async fn bank_payout_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<ApiResponse<BankPayout>>> {
    let signature = headers
        .get("x-webhook-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized("missing x-webhook-signature header".to_string()))?;

    let payout = state.payouts.handle_webhook(signature, &body).await?;
    Ok(ok("Payout webhook processed", payout))
}
