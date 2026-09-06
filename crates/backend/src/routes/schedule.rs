use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use shared::models::ScheduleItem;

pub use crate::state::ScheduleState;

/// Retrieves schedule drops filtered by user subscriptions and sorted with Free-to-Air first.
pub async fn get_schedule_handler(
    State(state): State<ScheduleState>,
) -> Result<Json<Vec<ScheduleItem>>, (StatusCode, String)> {
    match state.schedule_store.get_filtered_schedule().await {
        Ok(items) => Ok(Json(items)),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve schedule: {error}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::MockScheduleStore;
    use std::sync::Arc;

    #[tokio::test]
    async fn returns_ok_with_empty_schedule() {
        let state = ScheduleState {
            schedule_store: Arc::new(MockScheduleStore::new()),
        };
        let res = get_schedule_handler(State(state)).await;
        assert!(res.is_ok());
        assert_eq!(res.unwrap().0.len(), 0);
    }
}
