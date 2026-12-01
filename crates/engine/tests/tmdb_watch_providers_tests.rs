use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::{http::StatusCode, routing::get, Json, Router};
use engine::{
    ShowAvailabilityStore, ShowDetailStore, SqliteEngine, StorageEngine, TmdbClient,
    WatchProviderCacheStore, WatchlistStore,
};
use shared::models::{
    AvailabilityBadge, DateSource, EpisodeRecord, RegionalDate, RichShowDetail, WatchCategory,
};
use tempfile::TempDir;
use tokio::net::TcpListener;

#[tokio::test]
async fn tmdb_watch_providers_season_level_cache_and_tier3_resolution() {
    let dir = TempDir::new().unwrap();
    let engine = SqliteEngine::new(dir.path().join("wp_test.db"));
    engine.initialize().await.unwrap();
    let pool = engine.pool().await.unwrap();

    for (id, name) in [("sky_tv", "Sky TV"), ("now_tv", "NOW")] {
        sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES (?, ?, 'subscription')")
            .bind(id)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES (?, 1)")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }

    // Seed multi-season show The Gilded Age (81723)
    let detail = RichShowDetail {
        id: "81723".into(),
        title: "The Gilded Age".into(),
        origin_country: Some("US".into()),
        original_network: Some("HBO".into()),
        status: Some("Returning Series".into()),
        provider_ids: vec!["sky_tv".into(), "now_tv".into()],
        is_hydrated: true,
        ..Default::default()
    };
    let (past_date,): (String,) = sqlx::query_as("SELECT DATE('now', '-10 days')")
        .fetch_one(&pool)
        .await
        .unwrap();
    engine
        .upsert_rich_show_detail(
            &detail,
            &[],
            &[
                EpisodeRecord {
                    show_id: "81723".into(),
                    season_number: 3,
                    episode_number: 1,
                    name: "S3E1".into(),
                    air_date: Some("2025-06-22".into()),
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "81723".into(),
                    season_number: 4,
                    episode_number: 1,
                    name: "Ring the Bells".into(),
                    air_date: Some(past_date.clone()),
                    ..Default::default()
                },
            ],
        )
        .await
        .unwrap();
    engine.set_season_watched("81723", 3, true).await.unwrap();

    // Without season-level watch/providers cache, S4 stays in Tier 4 OriginDateFallback
    let before = engine.get_show_availability("81723").await.unwrap();
    assert!(matches!(
        before.badge,
        AvailabilityBadge::OriginDateFallback { .. }
    ));
    assert!(before.lacks_confirmed_uk_schedule);

    // Mock TMDB server serving /3/tv/81723/season/4/watch/providers
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = hits.clone();
    let app = Router::new().route(
        "/3/tv/81723/season/4/watch/providers",
        get(move || {
            let counter = hits_clone.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                (
                    StatusCode::OK,
                    Json(serde_json::json!({
                        "id": 81723,
                        "results": {
                            "GB": {
                                "link": "https://www.themoviedb.org/tv/81723/season/4/watch?locale=GB",
                                "flatrate": [
                                    { "provider_id": 39, "provider_name": "NOW" },
                                    { "provider_id": 29, "provider_name": "Sky Go" }
                                ]
                            }
                        }
                    })),
                )
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = TmdbClient::new()
        .with_base_url(format!("http://{addr}"))
        .with_api_key("test_key");

    let res = client
        .fetch_tv_watch_providers_cached("81723", Some(4), "GB", &engine)
        .await
        .unwrap();
    assert!(res.has_now_or_sky);
    assert_eq!(res.provider_ids, vec!["now_tv", "sky_tv"]);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // Second call hits 24h SQLite cache without hitting HTTP
    let cached = client
        .fetch_tv_watch_providers_cached("81723", Some(4), "GB", &engine)
        .await
        .unwrap();
    assert_eq!(cached.provider_ids, vec!["now_tv", "sky_tv"]);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert!(engine
        .get_fresh_watch_provider_cache("81723", 4, "GB", 86_400)
        .await
        .unwrap()
        .is_some());

    // Now S4 resolves to Tier 3 StreamingOnUk("NOW / Sky")
    let after = engine.get_show_availability("81723").await.unwrap();
    assert_eq!(
        after.category,
        WatchCategory::AvailableNow { in_progress: true }
    );
    assert_eq!(
        after.badge,
        AvailabilityBadge::StreamingOnUk("NOW / Sky".into())
    );
    assert!(!after.lacks_confirmed_uk_schedule);
    assert!(matches!(
        after.episode_status.get(&(4, 1)),
        Some(RegionalDate::Confirmed {
            source: DateSource::UkStreamingProvider,
            ..
        })
    ));

    handle.abort();
}
