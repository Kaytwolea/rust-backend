use axum::{extract::State, http::StatusCode, Json};

use crate::{
    api::{
        dto::auth::{
            MessageResponse, RegisterRequest, RegisterResponse, ResendOtpRequest,
            VerifyEmailRequest, VerifyOtpResult, VerifyPhoneRequest,
        },
        extract::ApiJson,
        response::{created, ok, ApiResponse},
        validation::{
            require_email, require_phone, validate_email, validate_otp_code, validate_phone,
            FieldErrors,
        },
    },
    domain::user::OtpPurpose,
    error::AppResult,
    AppState,
};

pub async fn register(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<RegisterRequest>,
) -> AppResult<(StatusCode, Json<ApiResponse<RegisterResponse>>)> {
    let mut errors = FieldErrors::new();
    let email = match validate_email(&req.email) {
        Ok(value) => Some(value),
        Err(message) => {
            errors.add("email", message);
            None
        }
    };
    let phone = match validate_phone(&req.phone) {
        Ok(value) => Some(value),
        Err(message) => {
            errors.add("phone", message);
            None
        }
    };
    if let (Some(email), Some(phone)) = (email, phone) {
        let user = state.auth.register(&email, &phone).await?;
        Ok(created(
            "Verification OTPs sent to email and phone number",
            RegisterResponse {
                user,
                message: "Verification OTPs sent to email and phone number",
            },
        ))
    } else {
        Err(errors.into_error())
    }
}

pub async fn verify_email(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<VerifyEmailRequest>,
) -> AppResult<Json<ApiResponse<VerifyOtpResult>>> {
    let mut errors = FieldErrors::new();
    if let Err(message) = validate_email(&req.email) {
        errors.add("email", message);
    }
    if let Err(message) = validate_otp_code(&req.code) {
        errors.add("code", message);
    }
    if !errors.is_empty() {
        return Err(errors.into_error());
    }

    let res = state.auth.verify_email(&req.email, &req.code).await?;
    Ok(ok("Email verified", res))
}

pub async fn verify_phone(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<VerifyPhoneRequest>,
) -> AppResult<Json<ApiResponse<VerifyOtpResult>>> {
    let mut errors = FieldErrors::new();
    if let Err(message) = validate_phone(&req.phone) {
        errors.add("phone", message);
    }
    if let Err(message) = validate_otp_code(&req.code) {
        errors.add("code", message);
    }
    if !errors.is_empty() {
        return Err(errors.into_error());
    }

    let res = state.auth.verify_phone(&req.phone, &req.code).await?;
    Ok(ok("Phone verified", res))
}

pub async fn resend_otp(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<ResendOtpRequest>,
) -> AppResult<Json<ApiResponse<MessageResponse>>> {
    match req.purpose {
        OtpPurpose::EmailVerification => {
            let email = req.email.as_deref().ok_or_else(|| {
                crate::api::validation::field_error(
                    "email",
                    "email is required for email_verification",
                )
            })?;
            require_email(email)?;
        }
        OtpPurpose::PhoneVerification => {
            let phone = req.phone.as_deref().ok_or_else(|| {
                crate::api::validation::field_error(
                    "phone",
                    "phone is required for phone_verification",
                )
            })?;
            require_phone(phone)?;
        }
    }

    state
        .auth
        .resend_otp(req.email.as_deref(), req.phone.as_deref(), req.purpose)
        .await?;
    Ok(ok(
        "OTP resent successfully",
        MessageResponse {
            message: "OTP resent successfully".to_string(),
        },
    ))
}
