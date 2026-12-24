use serde::{Deserialize, Serialize};

use crate::domain::user::{OtpPurpose, User};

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

#[derive(Debug, Serialize)]
pub struct MessageResponse {
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct RegisterResponse {
    pub user: User,
    pub message: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyOtpResult {
    pub user: User,
    pub access_token: Option<String>,
}
