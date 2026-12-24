use axum::{extract::State, Json};

use crate::{
    api::auth_extractor::AuthUser, error::AppResult, services::dashboard_service::DashboardView,
    AppState,
};

pub async fn get_dashboard(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<DashboardView>> {
    let view = state.dashboard.get_dashboard(&auth.user_id).await?;
    Ok(Json(view))
}
