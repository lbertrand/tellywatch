use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use engine::{ConfigStore, ScheduleMerger, ScheduleProvider, ScheduleStore, SubscriptionStore};
use shared::models::ScheduleItem;

pub use crate::state::ScheduleState;

/// Returns the configured region, falling back to "GB" when the store cannot provide one.
pub async fn configured_region(config_store: &dyn ConfigStore) -> String {
    config_store
        .get_region()
        .await
        .unwrap_or_else(|_| "GB".to_string())
}

/// Ingests schedule listings for `region` from `ScheduleProvider` into `ScheduleStore`.
/// Unmapped networks are registered dynamically through `subscription_store` before insertion.
pub async fn sync_uk_schedule(
    provider: &dyn ScheduleProvider,
    schedule_store: &dyn ScheduleStore,
    subscription_store: &dyn SubscriptionStore,
    region: &str,
) -> Result<usize, shared::models::EngineError> {
    let providers = subscription_store.get_all_providers(region).await?;
    let items = provider
        .fetch_schedule(region, &providers, subscription_store)
        .await?;
    if !items.is_empty() {
        schedule_store.insert_schedule_items(&items).await?;
    }
    Ok(items.len())
}

/// Retrieves schedule drops filtered by user subscriptions and sorted with Free-to-Air first.
/// Concurrently executes requests to TVMaze and TMDB, gracefully handling missing TMDB keys or rate limits.
pub async fn get_schedule_handler(
    State(state): State<ScheduleState>,
) -> Result<Json<Vec<ScheduleItem>>, (StatusCode, String)> {
    let tvmaze_fut = async {
        let mut items = state
            .schedule_store
            .get_filtered_schedule()
            .await
            .map_err(|error| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed to retrieve schedule: {error}"),
                )
            })?;

        if items.is_empty() {
            let region = configured_region(&*state.config_store).await;
            if let Ok(count) = sync_uk_schedule(
                &*state.schedule_provider,
                &*state.schedule_store,
                &*state.subscription_store,
                &region,
            )
            .await
            {
                if count > 0 {
                    if let Ok(refreshed) = state.schedule_store.get_filtered_schedule().await {
                        items = refreshed;
                    }
                }
            }
        }
        Ok::<Vec<ScheduleItem>, (StatusCode, String)>(items)
    };

    let tmdb_fut = async {
        let api_key = match state.config_store.get_tmdb_api_key().await {
            Ok(Some(key)) if !key.trim().is_empty() => key,
            _ => {
                tracing::warn!("TMDB API key missing or unconfigured");
                return Vec::new();
            }
        };

        let region = state
            .config_store
            .get_region()
            .await
            .unwrap_or_else(|_| "GB".to_string());
        let enabled_providers = match state.subscription_store.get_all_providers(&region).await {
            Ok(providers) => providers
                .into_iter()
                .filter(|p| p.is_enabled)
                .map(|p| p.id)
                .collect::<Vec<_>>(),
            Err(error) => {
                tracing::warn!("Failed to retrieve enabled subscriptions for TMDB: {error}");
                return Vec::new();
            }
        };

        match state
            .tmdb_provider
            .fetch_streaming_schedule(&api_key, &enabled_providers)
            .await
        {
            Ok(items) => items,
            Err(error) => {
                tracing::warn!("TMDB streaming schedule fetch failed or rate limited: {error}");
                Vec::new()
            }
        }
    };

    let (tvmaze_res, tmdb_items) = tokio::join!(tvmaze_fut, tmdb_fut);
    let tvmaze_items = tvmaze_res?;
    let items = ScheduleMerger::merge(tvmaze_items, tmdb_items);

    Ok(Json(items))
}

/// On-demand endpoint to trigger schedule sync from external provider into SQLite store.
pub async fn sync_schedule_handler(
    State(state): State<ScheduleState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let region = configured_region(&*state.config_store).await;
    match sync_uk_schedule(
        &*state.schedule_provider,
        &*state.schedule_store,
        &*state.subscription_store,
        &region,
    )
    .await
    {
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
    use engine::{
        MockConfigStore, MockMetadataProvider, MockScheduleProvider, MockScheduleStore,
        MockSubscriptionStore,
    };
    use std::sync::Arc;

    fn mock_schedule_state(
        store: Arc<dyn ScheduleStore>,
        provider: Arc<dyn ScheduleProvider>,
    ) -> ScheduleState {
        ScheduleState {
            schedule_store: store,
            schedule_provider: provider,
            tmdb_provider: Arc::new(MockMetadataProvider::new()),
            subscription_store: Arc::new(MockSubscriptionStore::new()),
            config_store: Arc::new(MockConfigStore::new()),
        }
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

    struct FailingProvider;
    #[async_trait::async_trait]
    impl ScheduleProvider for FailingProvider {
        async fn fetch_schedule(
            &self,
            _region: &str,
            _providers: &[shared::models::ProviderInfo],
            _subscription_store: &dyn SubscriptionStore,
        ) -> Result<Vec<ScheduleItem>, shared::models::EngineError> {
            Err(shared::models::EngineError::ConnectionFailed(
                "network timeout".into(),
            ))
        }
    }

    struct ZeroSyncTrackingScheduleStore {
        get_calls: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl ScheduleStore for ZeroSyncTrackingScheduleStore {
        async fn get_filtered_schedule(
            &self,
        ) -> Result<Vec<ScheduleItem>, shared::models::EngineError> {
            let count = self
                .get_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if count == 0 {
                Ok(vec![])
            } else {
                Ok(vec![ScheduleItem {
                    id: "unexpected".into(),
                    show_title: "Should Not Query Again".into(),
                    episode_title: "Bug".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2024-05-13".into(),
                    air_time: "20:00".into(),
                    provider_id: "bbc_iplayer".into(),
                    provider_name: "BBC iPlayer".into(),
                    is_free_to_air: true,
                    deep_link: None,
                    poster_url: None,
                    description: None,
                    network_name: None,
                    show_id: None,
                }])
            }
        }

        async fn insert_schedule_items(
            &self,
            _items: &[ScheduleItem],
        ) -> Result<(), shared::models::EngineError> {
            Ok(())
        }
    }

    mod when_handling_get_schedule {
        use super::*;

        mod given_empty_schedule {
            use super::*;

            #[tokio::test]
            async fn returns_ok_with_empty_schedule() {
                let state = mock_schedule_state(
                    Arc::new(MockScheduleStore::new()),
                    Arc::new(MockScheduleProvider::new()),
                );
                let res = get_schedule_handler(State(state)).await;
                assert!(res.is_ok());
                assert_eq!(res.unwrap().0.len(), 0);
            }
        }

        mod given_failing_schedule_store {
            use super::*;

            #[tokio::test]
            async fn returns_500_when_schedule_store_fails() {
                let state = mock_schedule_state(
                    Arc::new(FailingScheduleStore),
                    Arc::new(MockScheduleProvider::new()),
                );
                let res = get_schedule_handler(State(state)).await;
                assert!(res.is_err());
                let (status, msg) = res.unwrap_err();
                assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
                assert!(msg.contains("storage failed"));
            }
        }

        mod given_empty_store_and_zero_sync_count {
            use super::*;

            #[tokio::test]
            async fn zero_sync_count_does_not_trigger_secondary_filtered_query() {
                let store = Arc::new(ZeroSyncTrackingScheduleStore {
                    get_calls: std::sync::atomic::AtomicUsize::new(0),
                });
                let state = mock_schedule_state(
                    store.clone(),
                    Arc::new(MockScheduleProvider::new()), // returns empty vec, so count == 0
                );

                let res = get_schedule_handler(State(state)).await;
                assert!(res.is_ok());
                let items = res.unwrap().0;
                assert_eq!(items.len(), 0);
                assert_eq!(store.get_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
            }
        }

        mod given_empty_store_and_nonzero_sync_count {
            use super::*;

            #[tokio::test]
            async fn triggers_secondary_filtered_query_when_sync_succeeds() {
                let items = vec![ScheduleItem {
                    id: "sync_item".into(),
                    show_title: "Refreshed Show".into(),
                    episode_title: "Ep 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2024-05-13".into(),
                    air_time: "20:00".into(),
                    provider_id: "bbc_iplayer".into(),
                    provider_name: "BBC iPlayer".into(),
                    is_free_to_air: true,
                    deep_link: None,
                    poster_url: None,
                    description: None,
                    network_name: None,
                    show_id: None,
                }];
                let store = Arc::new(MockScheduleStore::new());
                let provider = Arc::new(MockScheduleProvider::with_items(items));
                let state = mock_schedule_state(store.clone(), provider);
                let res = get_schedule_handler(State(state)).await;
                assert!(res.is_ok());
                let returned = res.unwrap().0;
                assert_eq!(returned.len(), 1);
                assert_eq!(returned[0].id, "sync_item");
            }
        }
    }

    mod when_handling_sync_schedule {
        use super::*;

        mod given_successful_provider {
            use super::*;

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
                    description: None,
                    network_name: None,
                    show_id: None,
                }];
                let state = mock_schedule_state(
                    Arc::new(MockScheduleStore::new()),
                    Arc::new(MockScheduleProvider::with_items(items)),
                );
                let res = sync_schedule_handler(State(state)).await;
                assert!(res.is_ok());
                let val = res.unwrap().0;
                assert_eq!(val["status"], "ok");
                assert_eq!(val["synced_items"], 1);
            }
        }

        mod given_failing_provider {
            use super::*;

            #[tokio::test]
            async fn sync_schedule_handler_returns_500_on_provider_error() {
                let state = mock_schedule_state(
                    Arc::new(MockScheduleStore::new()),
                    Arc::new(FailingProvider),
                );
                let res = sync_schedule_handler(State(state)).await;
                assert!(res.is_err());
                let (status, msg) = res.unwrap_err();
                assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
                assert!(msg.contains("network timeout"));
            }
        }
    }
}
