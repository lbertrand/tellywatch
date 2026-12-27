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
        schedule_store.replace_tvmaze_schedule_items(&items).await?;
    }
    Ok(items.len())
}

/// Syncs UK XMLTV EPG programmes using any configured override URL(s) or the built-in multi-feed default for GB/UK.
pub async fn sync_uk_epg(
    client: &engine::XmltvEpgClient,
    store: &dyn engine::EpgStore,
    config_store: &dyn ConfigStore,
    region: &str,
    force: bool,
) -> Result<usize, shared::models::EngineError> {
    let override_url = config_store.get_xmltv_epg_url().await.ok().flatten();
    let urls = client.resolve_epg_urls(override_url.as_deref(), region);
    if urls.is_empty() {
        return Ok(0);
    }
    client.sync_epg_feeds(&urls, store, force).await
}

/// Syncs upcoming UK streaming drops from Movie of the Night Streaming Availability API v4.
/// Skips cleanly (`Ok(0)`) when no API key is configured.
pub async fn sync_streaming_availability(
    client: &engine::StreamingAvailabilityClient,
    store: &dyn engine::StreamingAvailabilityStore,
    config_store: &dyn ConfigStore,
    subscription_store: &dyn SubscriptionStore,
    region: &str,
    force: bool,
) -> Result<usize, shared::models::EngineError> {
    let Some(api_key) = config_store
        .get_streaming_availability_api_key()
        .await
        .ok()
        .flatten()
    else {
        return Ok(0);
    };
    let use_rapidapi = config_store
        .get_streaming_availability_use_rapidapi()
        .await
        .unwrap_or(false);
    let enabled_ids: Vec<String> = subscription_store
        .get_all_providers(region)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_enabled)
        .map(|p| p.id)
        .collect();
    let catalogs = engine::uk_catalogs_for_enabled_providers(&enabled_ids);
    client
        .sync_upcoming_changes(&api_key, use_rapidapi, region, &catalogs, store, force)
        .await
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

    let epg_fut = async {
        match &state.epg_store {
            Some(store) => store.get_epg_schedule_items().await.unwrap_or_default(),
            None => Vec::new(),
        }
    };

    let (tvmaze_res, tmdb_items, epg_items) = tokio::join!(tvmaze_fut, tmdb_fut, epg_fut);
    let mut linear_items = tvmaze_res?;
    if !epg_items.is_empty() {
        linear_items = ScheduleMerger::merge(linear_items, epg_items);
    }
    let items = ScheduleMerger::merge(linear_items, tmdb_items);

    Ok(Json(items))
}

#[derive(Debug, serde::Deserialize, Default)]
pub struct EpgSyncPayload {
    #[serde(default)]
    pub url: Option<String>,
}

/// On-demand endpoint to sync the configured UK XMLTV EPG feed into SQLite.
pub async fn sync_epg_handler(
    State(state): State<ScheduleState>,
    payload: Option<Json<EpgSyncPayload>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let client = state.epg_client.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "EPG client unavailable".to_string(),
        )
    })?;
    let store = state.epg_store.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "EPG store unavailable".to_string(),
        )
    })?;

    let url = match payload
        .and_then(|p| p.0.url)
        .filter(|u| !u.trim().is_empty())
    {
        Some(u) => u,
        None => {
            let override_url = state.config_store.get_xmltv_epg_url().await.map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed to read XMLTV EPG URL: {e}"),
                )
            })?;
            let region = configured_region(&*state.config_store).await;
            let urls = client.resolve_epg_urls(override_url.as_deref(), &region);
            if urls.is_empty() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "No XMLTV EPG URL configured".to_string(),
                ));
            }
            urls.join(",")
        }
    };

    match client.sync_epg_feed(&url, &**store, true).await {
        Ok(count) => Ok(Json(serde_json::json!({
            "status": "ok",
            "synced_programmes": count
        }))),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to sync UK XMLTV EPG: {error}"),
        )),
    }
}

/// On-demand endpoint to sync upcoming UK streaming drops from Streaming Availability API into SQLite.
pub async fn sync_streaming_availability_handler(
    State(state): State<ScheduleState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let client = state
        .streaming_availability_client
        .as_ref()
        .ok_or_else(|| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Streaming Availability client unavailable".to_string(),
            )
        })?;
    let store = state.streaming_availability_store.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "Streaming Availability store unavailable".to_string(),
        )
    })?;

    let api_key = state
        .config_store
        .get_streaming_availability_api_key()
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to read Streaming Availability API key: {e}"),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                "Streaming Availability API key is not configured".to_string(),
            )
        })?;

    let use_rapidapi = state
        .config_store
        .get_streaming_availability_use_rapidapi()
        .await
        .unwrap_or(false);
    let region = configured_region(&*state.config_store).await;
    let enabled_ids: Vec<String> = state
        .subscription_store
        .get_all_providers(&region)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_enabled)
        .map(|p| p.id)
        .collect();
    let catalogs = engine::uk_catalogs_for_enabled_providers(&enabled_ids);

    match client
        .sync_upcoming_changes(&api_key, use_rapidapi, &region, &catalogs, &**store, true)
        .await
    {
        Ok(count) => Ok(Json(serde_json::json!({
            "status": "ok",
            "synced_items": count
        }))),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to sync Streaming Availability: {error}"),
        )),
    }
}

/// On-demand endpoint to trigger schedule sync from external provider into SQLite store.
pub async fn sync_schedule_handler(
    State(state): State<ScheduleState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let region = configured_region(&*state.config_store).await;
    let tvmaze_count = match sync_uk_schedule(
        &*state.schedule_provider,
        &*state.schedule_store,
        &*state.subscription_store,
        &region,
    )
    .await
    {
        Ok(count) => count,
        Err(error) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to sync schedule: {error}"),
            ));
        }
    };

    let mut body = serde_json::json!({
        "status": "ok",
        "synced_items": tvmaze_count
    });

    if let (Some(client), Some(store)) = (&state.epg_client, &state.epg_store) {
        match sync_uk_epg(client, &**store, &*state.config_store, &region, true).await {
            Ok(epg_count) => {
                body["epg_synced_programmes"] = serde_json::json!(epg_count);
            }
            Err(error) => {
                tracing::warn!("Best-effort UK XMLTV EPG sync warning: {error}");
            }
        }
    }

    if let (Some(client), Some(store)) = (
        &state.streaming_availability_client,
        &state.streaming_availability_store,
    ) {
        match sync_streaming_availability(
            client,
            &**store,
            &*state.config_store,
            &*state.subscription_store,
            &region,
            true,
        )
        .await
        {
            Ok(sa_count) => {
                body["streaming_availability_synced_items"] = serde_json::json!(sa_count);
            }
            Err(error) => {
                tracing::warn!("Best-effort Streaming Availability sync warning: {error}");
            }
        }
    }

    Ok(Json(body))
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
            epg_store: None,
            epg_client: None,
            streaming_availability_store: None,
            streaming_availability_client: None,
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
