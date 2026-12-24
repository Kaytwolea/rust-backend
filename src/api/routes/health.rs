use axum::{extract::State, Json};

use crate::{
    api::response::{ok, ApiResponse},
    error::AppResult,
    AppState,
};
use serde::Serialize;

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
}

pub async fn health() -> Json<ApiResponse<HealthResponse>> {
    ok(
        "Service is healthy",
        HealthResponse {
            status: "ok",
            service: "crypto-ngn-backend",
        },
    )
}

pub async fn ready(State(state): State<AppState>) -> AppResult<Json<ApiResponse<HealthResponse>>> {
    sqlx::query("SELECT 1").execute(&state.pool).await?;
    Ok(ok(
        "Service is ready",
        HealthResponse {
            status: "ready",
            service: "crypto-ngn-backend",
        },
    ))
}
