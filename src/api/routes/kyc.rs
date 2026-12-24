use axum::{extract::State, Json};

use crate::{
    api::{
        auth_extractor::AuthUser,
        dto::kyc::{KycProfileResponse, SubmitBvnRequest},
        extract::ApiJson,
        response::{ok, ApiResponse},
        validation::{validate_bvn, FieldErrors},
    },
    error::{AppError, AppResult},
    AppState,
};

pub async fn submit_bvn(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(req): ApiJson<SubmitBvnRequest>,
) -> AppResult<Json<ApiResponse<KycProfileResponse>>> {
    if let Err(message) = validate_bvn(&req.bvn) {
        let mut errors = FieldErrors::new();
        errors.add("bvn", message);
        return Err(errors.into_error());
    }

    let profile = state.kyc.submit_bvn(&auth.user_id, &req.bvn).await?;
    let full_name = profile.full_name();
    Ok(ok(
        "BVN verified",
        KycProfileResponse {
            verified: true,
            full_name,
            profile,
        },
    ))
}

pub async fn get_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<ApiResponse<KycProfileResponse>>> {
    let profile =
        state.kyc.get_profile(&auth.user_id).await?.ok_or_else(|| {
            AppError::NotFound("KYC profile not found; submit BVN first".to_string())
        })?;
    let full_name = profile.full_name();
    Ok(ok(
        "KYC profile retrieved",
        KycProfileResponse {
            verified: true,
            full_name,
            profile,
        },
    ))
}
