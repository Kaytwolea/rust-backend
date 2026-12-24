use axum::{extract::State, http::StatusCode, Json};
use serde::Serialize;

use crate::{error::AppResult, AppState};

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
}

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "crypto-ngn-backend",
    })
}

pub async fn ready(State(state): State<AppState>) -> AppResult<(StatusCode, Json<HealthResponse>)> {
    sqlx::query("SELECT 1").execute(&state.pool).await?;
    Ok((
        StatusCode::OK,
        Json(HealthResponse {
            status: "ready",
            service: "crypto-ngn-backend",
        }),
    ))
}
