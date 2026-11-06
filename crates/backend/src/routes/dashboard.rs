use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use shared::models::DashboardData;

pub use crate::state::DashboardState;

/// Handler for `GET /api/v1/dashboard`.
///
/// Queries `DashboardStore` for integrated upcoming drops, trending titles matching
/// enabled subscriptions, and continue watching / up next entries in an atomic payload.
pub async fn get_dashboard_handler(
    State(state): State<DashboardState>,
) -> Result<Json<DashboardData>, (StatusCode, String)> {
    match state.dashboard_store.get_dashboard_data().await {
        Ok(data) => Ok(Json(data)),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve dashboard data: {error}"),
        )),
    }
}

/// Router providing the `GET /api/v1/dashboard` route.
pub struct DashboardRouter;

impl DashboardRouter {
    pub fn router() -> Router<crate::state::ServerState> {
        Router::new().route("/api/v1/dashboard", get(get_dashboard_handler))
    }
}
