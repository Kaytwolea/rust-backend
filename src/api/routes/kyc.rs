use axum::{extract::State, Json};
use serde::Serialize;

use crate::{
    api::{auth_extractor::AuthUser, dto::SubmitBvnRequest},
    domain::user::KycProfile,
    error::{AppError, AppResult},
    AppState,
};

#[derive(Serialize)]
pub struct KycProfileResponse {
    pub verified: bool,
    pub full_name: String,
    pub profile: KycProfile,
}

pub async fn submit_bvn(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<SubmitBvnRequest>,
) -> AppResult<Json<KycProfileResponse>> {
    let profile = state.kyc.submit_bvn(&auth.user_id, &req.bvn).await?;
    let full_name = profile.full_name();
    Ok(Json(KycProfileResponse {
        verified: true,
        full_name,
        profile,
    }))
}

pub async fn get_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<KycProfileResponse>> {
    let profile =
        state.kyc.get_profile(&auth.user_id).await?.ok_or_else(|| {
            AppError::NotFound("KYC profile not found; submit BVN first".to_string())
        })?;
    let full_name = profile.full_name();
    Ok(Json(KycProfileResponse {
        verified: true,
        full_name,
        profile,
    }))
}
