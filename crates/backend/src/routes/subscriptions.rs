use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use shared::models::EngineError;
use shared::models::SubscriptionUpdateRequest;

pub use crate::state::SubscriptionState;

/// Handler for `GET /api/v1/config/subscriptions`.
///
/// Returns HTTP 200 OK with `Vec<ProviderInfo>` representing all available UK providers
/// and their active subscription status.
pub async fn get_subscriptions_handler(
    State(state): State<SubscriptionState>,
) -> impl IntoResponse {
    let region = state
        .config_store
        .get_region()
        .await
        .unwrap_or_else(|_| "GB".to_string());
    match state.subscription_store.get_all_providers(&region).await {
        Ok(providers) => (StatusCode::OK, Json(providers)).into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Failed to retrieve subscriptions: {error}")
            })),
        )
            .into_response(),
    }
}

/// Handler for `POST /api/v1/config/subscriptions`.
///
/// Updates the enabled UK provider subscriptions.
/// If any provider ID is unknown, returns HTTP 400 Bad Request and leaves existing DB state intact.
/// If valid, updates subscriptions and returns HTTP 200 OK.
pub async fn update_subscriptions_handler(
    State(state): State<SubscriptionState>,
    Json(payload): Json<SubscriptionUpdateRequest>,
) -> impl IntoResponse {
    match state
        .subscription_store
        .update_subscriptions(&payload.enabled_provider_ids)
        .await
    {
        Ok(()) => {
            if let Some(ref backup) = state.backup_coordinator {
                backup.notify_user_state_changed();
            }
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "status": "ok"
                })),
            )
                .into_response()
        }
        Err(EngineError::NotFound(message)) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": message
            })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Failed to update subscriptions: {error}")
            })),
        )
            .into_response(),
    }
}
