use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use engine::{ScheduleProvider, ScheduleStore};
use shared::models::ScheduleItem;

pub use crate::state::ScheduleState;

/// Ingests UK schedule listings from `ScheduleProvider` into `ScheduleStore`.
pub async fn sync_uk_schedule(
    provider: &dyn ScheduleProvider,
    store: &dyn ScheduleStore,
) -> Result<usize, shared::models::EngineError> {
    let items = provider.fetch_uk_schedule().await?;
    if !items.is_empty() {
        store.insert_schedule_items(&items).await?;
    }
    Ok(items.len())
}

/// Retrieves schedule drops filtered by user subscriptions and sorted with Free-to-Air first.
/// Auto-syncs from provider if schedule store is currently empty.
pub async fn get_schedule_handler(
    State(state): State<ScheduleState>,
) -> Result<Json<Vec<ScheduleItem>>, (StatusCode, String)> {
    let mut items = match state.schedule_store.get_filtered_schedule().await {
        Ok(items) => items,
        Err(error) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve schedule: {error}"),
            ));
        }
    };

    if items.is_empty() {
        if let Ok(count) = sync_uk_schedule(&*state.schedule_provider, &*state.schedule_store).await
        {
            if count > 0 {
                if let Ok(refreshed) = state.schedule_store.get_filtered_schedule().await {
                    items = refreshed;
                }
            }
        }
    }

    Ok(Json(items))
}

/// On-demand endpoint to trigger schedule sync from external provider into SQLite store.
pub async fn sync_schedule_handler(
    State(state): State<ScheduleState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    match sync_uk_schedule(&*state.schedule_provider, &*state.schedule_store).await {
        Ok(count) => Ok(Json(serde_json::json!({
            "status": "ok",
            "synced_items": count
        }))),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to sync schedule: {error}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{MockScheduleProvider, MockScheduleStore};
    use std::sync::Arc;

    #[tokio::test]
    async fn returns_ok_with_empty_schedule() {
        let state = ScheduleState {
            schedule_store: Arc::new(MockScheduleStore::new()),
            schedule_provider: Arc::new(MockScheduleProvider::new()),
        };
        let res = get_schedule_handler(State(state)).await;
        assert!(res.is_ok());
        assert_eq!(res.unwrap().0.len(), 0);
    }

    struct FailingScheduleStore;
    #[async_trait::async_trait]
    impl ScheduleStore for FailingScheduleStore {
        async fn get_filtered_schedule(
            &self,
        ) -> Result<Vec<ScheduleItem>, shared::models::EngineError> {
            Err(shared::models::EngineError::DatabaseError(
                "storage failed".into(),
            ))
        }
        async fn insert_schedule_items(
            &self,
            _items: &[ScheduleItem],
        ) -> Result<(), shared::models::EngineError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn returns_500_when_schedule_store_fails() {
        let state = ScheduleState {
            schedule_store: Arc::new(FailingScheduleStore),
            schedule_provider: Arc::new(MockScheduleProvider::new()),
        };
        let res = get_schedule_handler(State(state)).await;
        assert!(res.is_err());
        let (status, msg) = res.unwrap_err();
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(msg.contains("storage failed"));
    }

    #[tokio::test]
    async fn sync_schedule_handler_returns_ok_count() {
        let items = vec![ScheduleItem {
            id: "sync_1".into(),
            show_title: "Line of Duty".into(),
            episode_title: "Episode 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2024-05-13".into(),
            air_time: "21:00".into(),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            is_free_to_air: true,
            deep_link: None,
            poster_url: None,
        }];
        let state = ScheduleState {
            schedule_store: Arc::new(MockScheduleStore::new()),
            schedule_provider: Arc::new(MockScheduleProvider::with_items(items)),
        };
        let res = sync_schedule_handler(State(state)).await;
        assert!(res.is_ok());
        let val = res.unwrap().0;
        assert_eq!(val["status"], "ok");
        assert_eq!(val["synced_items"], 1);
    }

    struct FailingProvider;
    #[async_trait::async_trait]
    impl ScheduleProvider for FailingProvider {
        async fn fetch_uk_schedule(
            &self,
        ) -> Result<Vec<ScheduleItem>, shared::models::EngineError> {
            Err(shared::models::EngineError::ConnectionFailed(
                "network timeout".into(),
            ))
        }
    }

    #[tokio::test]
    async fn sync_schedule_handler_returns_500_on_provider_error() {
        let state = ScheduleState {
            schedule_store: Arc::new(MockScheduleStore::new()),
            schedule_provider: Arc::new(FailingProvider),
        };
        let res = sync_schedule_handler(State(state)).await;
        assert!(res.is_err());
        let (status, msg) = res.unwrap_err();
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(msg.contains("network timeout"));
    }
}
