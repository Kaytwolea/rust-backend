use axum::{extract::State, http::StatusCode, Json};
use serde::Serialize;

use crate::{
    api::dto::{
        MessageResponse, RegisterRequest, ResendOtpRequest, VerifyEmailRequest, VerifyPhoneRequest,
    },
    domain::user::User,
    error::AppResult,
    services::auth_service::VerifyOtpResult,
    AppState,
};

#[derive(Serialize)]
pub struct RegisterResponse {
    pub user: User,
    pub message: &'static str,
}

pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> AppResult<(StatusCode, Json<RegisterResponse>)> {
    let user = state.auth.register(&req.email, &req.phone).await?;
    Ok((
        StatusCode::CREATED,
        Json(RegisterResponse {
            user,
            message: "Verification OTPs sent to email and phone number",
        }),
    ))
}

pub async fn verify_email(
    State(state): State<AppState>,
    Json(req): Json<VerifyEmailRequest>,
) -> AppResult<Json<VerifyOtpResult>> {
    let res = state.auth.verify_email(&req.email, &req.code).await?;
    Ok(Json(res))
}

pub async fn verify_phone(
    State(state): State<AppState>,
    Json(req): Json<VerifyPhoneRequest>,
) -> AppResult<Json<VerifyOtpResult>> {
    let res = state.auth.verify_phone(&req.phone, &req.code).await?;
    Ok(Json(res))
}

pub async fn resend_otp(
    State(state): State<AppState>,
    Json(req): Json<ResendOtpRequest>,
) -> AppResult<Json<MessageResponse>> {
    state
        .auth
        .resend_otp(req.email.as_deref(), req.phone.as_deref(), req.purpose)
        .await?;
    Ok(Json(MessageResponse {
        message: "OTP resent successfully".to_string(),
    }))
}
