use axum::{extract::State, Json};

use crate::{
    api::{
        auth_extractor::AuthUser,
        dto::dashboard::DashboardView,
        response::{ok, ApiResponse},
    },
    error::AppResult,
    AppState,
};

pub async fn get_dashboard(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<ApiResponse<DashboardView>>> {
    let view = state.dashboard.get_dashboard(&auth.user_id).await?;
    Ok(ok("Dashboard retrieved", view))
}
