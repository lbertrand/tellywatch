use axum::{
    extract::{Path, Query},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use engine::{
    CatalogEnricher, CatalogStore, ImageCacheStore, LocalImageStore, ShowMetadataUpdate,
    ShowSyncStatus, SqliteEngine, StorageEngine, TmdbPrefetcher,
};
use shared::models::ShowSearchResult;
use std::net::SocketAddr;
use std::sync::Arc;

#[tokio::test]
async fn given_identical_title_matches_when_searching_then_results_ordered_by_popularity_desc() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_popularity_order.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let shows = vec![
        ShowSearchResult {
            id: "au_version".into(),
            title: "Who Do You Think You Are?".into(),
            release_year: Some(2008),
            overview: Some("Australian genealogy documentary series.".into()),
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(3.5),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "uk_version".into(),
            title: "Who Do You Think You Are?".into(),
            release_year: Some(2004),
            overview: Some("UK original genealogy documentary series.".into()),
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(42.0),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "us_version".into(),
            title: "Who Do You Think You Are?".into(),
            release_year: Some(2010),
            overview: Some("US adaptation genealogy documentary series.".into()),
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(18.2),
            imdb_id: None,
            tvdb_id: None,
        },
    ];

    engine.upsert_shows(&shows).await.unwrap();

    let results = engine
        .search_shows("Who Do You Think You Are")
        .await
        .unwrap();
    assert_eq!(results.len(), 3);
    assert_eq!(
        results[0].id, "uk_version",
        "Most popular (42.0) must be first"
    );
    assert_eq!(
        results[1].id, "us_version",
        "Second most popular (18.2) must be second"
    );
    assert_eq!(
        results[2].id, "au_version",
        "Least popular (3.5) must be third"
    );
}

#[tokio::test]
async fn given_batch_metadata_updates_when_executed_then_persists_in_sqlite() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_batch_updates.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let shows = vec![
        ShowSearchResult {
            id: "show_a".into(),
            title: "Series Alpha".into(),
            release_year: None,
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(10.0),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_b".into(),
            title: "Series Beta".into(),
            release_year: None,
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(20.0),
            imdb_id: None,
            tvdb_id: None,
        },
    ];
    engine.upsert_shows(&shows).await.unwrap();

    let updates = vec![
        ShowMetadataUpdate {
            id: "show_a".into(),
            poster_url: Some("/api/v1/images/posters/show_a.jpg".into()),
            release_year: Some(2021),
            overview: Some("Overview Alpha".into()),
            poster_status: None,
            imdb_id: None,
            tvdb_id: None,
            metadata_status: Some(ShowSyncStatus::Completed),
            ..Default::default()
        },
        ShowMetadataUpdate {
            id: "show_b".into(),
            poster_url: Some("/api/v1/images/posters/show_b.jpg".into()),
            release_year: Some(2022),
            overview: Some("Overview Beta".into()),
            poster_status: None,
            imdb_id: None,
            tvdb_id: None,
            metadata_status: Some(ShowSyncStatus::Completed),
            ..Default::default()
        },
    ];

    engine.update_shows_metadata_batch(&updates).await.unwrap();

    let a = engine.get_show_by_id("show_a").await.unwrap().unwrap();
    assert_eq!(
        a.poster_url.as_deref(),
        Some("/api/v1/images/posters/show_a.jpg")
    );
    assert_eq!(a.release_year, Some(2021));
    assert_eq!(a.overview.as_deref(), Some("Overview Alpha"));

    let b = engine.get_show_by_id("show_b").await.unwrap().unwrap();
    assert_eq!(
        b.poster_url.as_deref(),
        Some("/api/v1/images/posters/show_b.jpg")
    );
    assert_eq!(b.release_year, Some(2022));
    assert_eq!(b.overview.as_deref(), Some("Overview Beta"));
}

#[tokio::test]
async fn given_search_results_with_details_missing_when_enriched_then_batches_updates_concurrently()
{
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_concurrent_enrich.db");
    let cache_dir = temp_dir.path().join("cache");
    let image_store = Arc::new(LocalImageStore::new(&cache_dir));
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    // Mock TMDB HTTP server responding to show details and posters
    let app = Router::new()
        .route(
            "/tv/{id}",
            get(
                |Path(id): Path<String>,
                 Query(_params): Query<std::collections::HashMap<String, String>>| async move {
                    if id == "101" {
                        Json(serde_json::json!({
                            "id": 101,
                            "name": "Planet Earth",
                            "first_air_date": "2006-03-05",
                            "overview": "David Attenborough celebrates nature.",
                            "poster_path": "/planet_earth.jpg"
                        }))
                        .into_response()
                    } else if id == "102" {
                        Json(serde_json::json!({
                            "id": 102,
                            "name": "Blue Planet",
                            "first_air_date": "2001-09-12",
                            "overview": "Exploration of marine life.",
                            "poster_path": "/blue_planet.jpg"
                        }))
                        .into_response()
                    } else {
                        axum::http::StatusCode::NOT_FOUND.into_response()
                    }
                },
            ),
        )
        .route(
            "/w500/{filename}",
            get(|| async {
                (
                    [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                    vec![0xFF, 0xD8, 0xFF, 0xE0],
                )
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let shows = vec![
        ShowSearchResult {
            id: "101".into(),
            title: "Planet Earth".into(),
            release_year: None,
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(50.0),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "102".into(),
            title: "Blue Planet".into(),
            release_year: None,
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(40.0),
            imdb_id: None,
            tvdb_id: None,
        },
    ];
    engine.upsert_shows(&shows).await.unwrap();

    let prefetcher = TmdbPrefetcher::new()
        .with_base_url(format!("http://{addr}"))
        .with_image_base_url(format!("http://{addr}/w500"))
        .with_api_key("valid_key");

    let initial = prefetcher
        .enrich_query("Planet", engine.clone(), image_store.clone())
        .await
        .unwrap();
    assert_eq!(initial.len(), 2);

    // Wait for the single background task with bounded concurrency to batch update
    let mut both_hydrated = false;
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        let s1 = engine.get_show_by_id("101").await.unwrap().unwrap();
        let s2 = engine.get_show_by_id("102").await.unwrap().unwrap();
        if s1.release_year == Some(2006)
            && s2.release_year == Some(2001)
            && image_store.has_poster("101.jpg").await.unwrap()
            && image_store.has_poster("102.jpg").await.unwrap()
        {
            both_hydrated = true;
            break;
        }
    }
    assert!(
        both_hydrated,
        "Background task must batch hydrate both shows into SQLite"
    );

    server.abort();
}
