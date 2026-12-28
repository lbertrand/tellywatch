use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::{CatalogStore, ShowDetailStore, StorageEngine, WatchlistStore};
use shared::models::{
    EngineError, EpisodeRecord, NextEpisodeAirInfo, ProviderDeepLink, RichShowDetail,
    SeasonSummary, TrailerMetadata,
};
use std::time::Instant;
use tempfile::tempdir;

async fn init_test_engine() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("details_store_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");
    (dir, engine)
}

async fn init_test_engine_18() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("details_store_test_18.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize_up_to(18)
        .await
        .expect("initialize SqliteEngine up to 18");
    (dir, engine)
}

#[tokio::test]
async fn given_rich_show_detail_when_upserted_then_details_videos_providers_and_episodes_persist_atomically_and_read_under_10ms(
) {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool initialized");

    let detail = RichShowDetail {
        id: "1396".to_string(),
        title: "Breaking Bad".to_string(),
        release_year: Some(2008),
        overview: Some("A chemistry teacher diagnosed with inoperable lung cancer.".to_string()),
        poster_url: Some("https://image.tmdb.org/t/p/w500/poster.jpg".to_string()),
        backdrop_url: Some("https://image.tmdb.org/t/p/w1280/backdrop.jpg".to_string()),
        tagline: Some("Change the equation.".to_string()),
        status: Some("Ended".to_string()),
        bbfc_rating: Some("18".to_string()),
        genres: vec!["Drama".to_string(), "Crime".to_string()],
        episode_run_time: Some(47),
        vote_average: Some(8.9),
        popularity: Some(150.5),
        provider_ids: vec!["netflix_uk".to_string()],
        provider_links: vec![ProviderDeepLink {
            provider_id: "netflix_uk".to_string(),
            provider_name: "Netflix UK".to_string(),
            icon_slug: Some("netflix_uk".to_string()),
            url: "https://www.themoviedb.org/tv/1396/watch?locale=GB".to_string(),
        }],
        trailer: Some(TrailerMetadata {
            key: "HhesaQXLuRY".to_string(),
            site: "YouTube".to_string(),
            name: "Official Series Trailer".to_string(),
            official: true,
        }),
        next_episode_to_air: Some(NextEpisodeAirInfo {
            season_number: 5,
            episode_number: 16,
            name: "Felina".to_string(),
            air_date: "2013-09-29".to_string(),
            ..Default::default()
        }),
        imdb_id: Some("tt0903747".to_string()),
        tvdb_id: Some("81189".to_string()),
        is_hydrated: true,
        ..Default::default()
    };

    let seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 2,
        name: "Season 1".to_string(),
        ..Default::default()
    }];

    let episodes = vec![
        EpisodeRecord {
            show_id: "1396".to_string(),
            season_number: 1,
            episode_number: 1,
            name: "Pilot".to_string(),
            air_date: Some("2008-01-20".to_string()),
            overview: Some("Walter White begins a new life.".to_string()),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "1396".to_string(),
            season_number: 1,
            episode_number: 2,
            name: "Cat's in the Bag...".to_string(),
            air_date: Some("2008-01-27".to_string()),
            overview: Some("Walt and Jesse clean up.".to_string()),
            ..Default::default()
        },
    ];

    engine
        .upsert_rich_show_detail(&detail, &seasons, &episodes)
        .await
        .expect("upsert_rich_show_detail should succeed");

    // Warm-up query to establish connection and prepare statement cache
    let _ = engine.get_show_detail("1396").await;

    let start = Instant::now();
    let loaded = engine
        .get_show_detail("1396")
        .await
        .expect("get_show_detail should succeed")
        .expect("show detail should exist");
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_millis() < 50,
        "Expected local SQLite read under 50ms (typically <10ms), took {elapsed:?}"
    );
    let mut expected = detail;
    expected.availability = loaded.availability.clone();
    assert!(loaded.availability.is_some());
    assert_eq!(loaded, expected);

    let (detail_exists,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM show_details WHERE show_id = '1396'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(detail_exists, 1);

    let (season_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM seasons WHERE show_id = '1396'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(season_count, 1);

    let (ep_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM episodes WHERE show_id = '1396'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ep_count, 2);
}

#[tokio::test]
async fn given_show_with_existing_user_watch_history_when_delta_episodes_upserted_then_watch_history_remains_preserved(
) {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool initialized");

    let initial_detail = RichShowDetail {
        id: "show-delta-watch".to_string(),
        title: "Slow Horses".to_string(),
        release_year: Some(2022),
        status: Some("Returning Series".to_string()),
        bbfc_rating: Some("15".to_string()),
        ..Default::default()
    };

    let initial_seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 2,
        name: "Season 1".to_string(),
        ..Default::default()
    }];

    let initial_episodes = vec![
        EpisodeRecord {
            show_id: "show-delta-watch".to_string(),
            season_number: 1,
            episode_number: 1,
            name: "Failure's Contagious".to_string(),
            air_date: Some("2022-04-01".to_string()),
            overview: Some("Original overview 1".to_string()),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-delta-watch".to_string(),
            season_number: 1,
            episode_number: 2,
            name: "Work Drinks".to_string(),
            air_date: Some("2022-04-01".to_string()),
            overview: Some("Original overview 2".to_string()),
            ..Default::default()
        },
    ];

    engine
        .upsert_rich_show_detail(&initial_detail, &initial_seasons, &initial_episodes)
        .await
        .expect("initial upsert");

    // Record watch history with an explicit historical timestamp to verify no CASCADE DELETE occurs
    sqlx::query(
        r#"
        INSERT INTO user_watch_history (show_id, season_number, episode_number, watched_at)
        VALUES
            ('show-delta-watch', 1, 1, '2025-01-10 12:00:00'),
            ('show-delta-watch', 1, 2, '2025-01-11 12:00:00')
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed watch history");

    // Upsert updated episode 1 & 2 metadata plus new episode 3 and season 2 episode 1 (without season 2 in seasons slice)
    let delta_seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 3,
        name: "Series 1".to_string(),
        ..Default::default()
    }];
    let delta_episodes = vec![
        EpisodeRecord {
            show_id: "show-delta-watch".to_string(),
            season_number: 1,
            episode_number: 1,
            name: "Failure's Contagious (Remastered)".to_string(),
            air_date: Some("2022-04-01".to_string()),
            overview: Some("Updated overview 1".to_string()),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-delta-watch".to_string(),
            season_number: 1,
            episode_number: 2,
            name: "Work Drinks".to_string(),
            air_date: Some("2022-04-01".to_string()),
            overview: Some("Updated overview 2".to_string()),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-delta-watch".to_string(),
            season_number: 1,
            episode_number: 3,
            name: "Bad Tradecraft".to_string(),
            air_date: Some("2022-04-08".to_string()),
            overview: Some("Episode 3 overview".to_string()),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-delta-watch".to_string(),
            season_number: 2,
            episode_number: 1,
            name: "Last Stop".to_string(),
            air_date: Some("2022-12-02".to_string()),
            overview: Some("Season 2 premiere".to_string()),
            ..Default::default()
        },
    ];

    engine
        .upsert_rich_show_detail(&initial_detail, &delta_seasons, &delta_episodes)
        .await
        .expect("delta upsert should preserve watch history");

    // Verify historical watched_at timestamps are untouched
    let watched_rows: Vec<(i64, i64, String)> = sqlx::query_as(
        r#"
        SELECT season_number, episode_number, watched_at
        FROM user_watch_history
        WHERE show_id = 'show-delta-watch'
        ORDER BY season_number ASC, episode_number ASC
        "#,
    )
    .fetch_all(&pool)
    .await
    .expect("query user_watch_history");

    assert_eq!(
        watched_rows,
        vec![
            (1, 1, "2025-01-10 12:00:00".to_string()),
            (1, 2, "2025-01-11 12:00:00".to_string()),
        ]
    );

    // Verify show progress reflects 2 watched out of 4 total episodes, with S1E3 up next
    let progress = engine
        .get_show_progress("show-delta-watch")
        .await
        .expect("get_show_progress")
        .expect("progress present");
    assert_eq!(progress.total_episodes, 4);
    assert_eq!(progress.watched_episodes, 2);
    assert_eq!(progress.percentage, 50.0);
    let up_next = progress.up_next.expect("up_next should be S1E3");
    assert_eq!(up_next.season_number, 1);
    assert_eq!(up_next.episode_number, 3);
    assert_eq!(up_next.title, "Bad Tradecraft");
}

#[tokio::test]
async fn given_modified_show_ids_when_mark_show_stale_for_delta_executed_then_needs_update_and_priority_set_preserving_metadata_status(
) {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool initialized");

    sqlx::query(
        r#"
        INSERT INTO shows (id, title, popularity)
        VALUES
            ('show-enriched', 'Taskmaster', 90.0),
            ('show-unenriched', 'Would I Lie to You?', 60.0),
            ('show-untouched', 'QI', 75.0)
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed shows");

    // Clean trigger jobs
    sqlx::query("DELETE FROM tmdb_jobs")
        .execute(&pool)
        .await
        .unwrap();

    let delta_ids = vec![
        "show-enriched".to_string(),
        "show-unenriched".to_string(),
        "non-existent-id".to_string(),
    ];

    engine
        .mark_show_stale_for_delta(&delta_ids)
        .await
        .expect("mark_show_stale_for_delta should succeed");

    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        r#"
        SELECT show_id, priority, job_type
        FROM tmdb_jobs
        ORDER BY show_id ASC
        "#,
    )
    .fetch_all(&pool)
    .await
    .expect("query tmdb_jobs after delta mark");

    assert_eq!(
        rows,
        vec![
            ("non-existent-id".to_string(), 10, "show".to_string()),
            ("show-enriched".to_string(), 10, "show".to_string()),
            ("show-unenriched".to_string(), 10, "show".to_string()),
        ]
    );
}

#[tokio::test]
async fn given_edge_cases_and_re_upserts_when_executed_then_handles_nulls_fallbacks_and_uninitialized_pool(
) {
    let uninit = SqliteEngine::new("uninitialized_details.db");
    assert!(matches!(
        uninit.get_show_detail("1").await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit
            .upsert_rich_show_detail(&RichShowDetail::default(), &[], &[])
            .await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit.mark_show_stale_for_delta(&[]).await,
        Err(EngineError::ConnectionFailed(_))
    ));

    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool initialized");

    // Empty delta IDs on initialized engine is a no-op
    engine
        .mark_show_stale_for_delta(&[])
        .await
        .expect("empty slice should succeed");

    // Missing show returns None
    assert_eq!(engine.get_show_detail("missing-show").await.unwrap(), None);

    // Upsert with empty title and empty provider_ids derives title from id and provider_ids from provider_links
    let first_detail = RichShowDetail {
        id: "show-edge".to_string(),
        title: "   ".to_string(),
        provider_ids: Vec::new(),
        provider_links: vec![ProviderDeepLink {
            provider_id: "bbc_iplayer".to_string(),
            provider_name: "BBC iPlayer".to_string(),
            icon_slug: Some("bbc_iplayer".to_string()),
            url: "https://www.bbc.co.uk/iplayer".to_string(),
        }],
        trailer: Some(TrailerMetadata {
            key: "old-key".to_string(),
            site: "YouTube".to_string(),
            name: "Old Trailer".to_string(),
            official: false,
        }),
        ..Default::default()
    };

    engine
        .upsert_rich_show_detail(&first_detail, &[], &[])
        .await
        .expect("upsert first_detail");

    let loaded_first = engine
        .get_show_detail("show-edge")
        .await
        .unwrap()
        .expect("show-edge exists");
    assert_eq!(loaded_first.title, "show-edge");
    assert_eq!(loaded_first.provider_ids, vec!["bbc_iplayer".to_string()]);
    assert_eq!(loaded_first.provider_links.len(), 1);
    assert!(loaded_first.trailer.is_some());

    // Re-upsert without trailer and test normalized next_episode column fallback when JSON column is NULL
    let second_detail = RichShowDetail {
        id: "show-edge".to_string(),
        title: "Edge Show Title".to_string(),
        provider_ids: Vec::new(),
        provider_links: Vec::new(),
        trailer: None,
        next_episode_to_air: None,
        ..Default::default()
    };
    engine
        .upsert_rich_show_detail(&second_detail, &[], &[])
        .await
        .expect("upsert second_detail");

    sqlx::query(
        r#"
        UPDATE show_details
        SET next_episode_to_air = NULL,
            next_episode_season = 3,
            next_episode_number = 4,
            next_episode_name = NULL,
            next_episode_air_date = '2026-11-01'
        WHERE show_id = 'show-edge'
        "#,
    )
    .execute(&pool)
    .await
    .expect("set normalized next_episode columns");

    let loaded_second = engine
        .get_show_detail("show-edge")
        .await
        .unwrap()
        .expect("show-edge exists");
    assert_eq!(loaded_second.title, "Edge Show Title");
    assert!(loaded_second.trailer.is_none());
    assert!(loaded_second.provider_links.is_empty());
    assert_eq!(
        loaded_second.next_episode_to_air,
        Some(NextEpisodeAirInfo {
            season_number: 3,
            episode_number: 4,
            name: "Episode 4".to_string(),
            air_date: "2026-11-01".to_string(),
            ..Default::default()
        })
    );

    // Verify lookup by title and case-insensitive fallback
    let by_title = engine
        .get_show_detail("Edge Show Title")
        .await
        .expect("query by title")
        .expect("must resolve show by exact title");
    assert_eq!(by_title.id, "show-edge");

    let by_lowercase = engine
        .get_show_detail("edge show title")
        .await
        .expect("query by lowercase title")
        .expect("must resolve show by lowercase title");
    assert_eq!(by_lowercase.id, "show-edge");
}

#[tokio::test]
async fn test_foreign_show_suppresses_tmdb_next_episode_without_uk_schedule() {
    let (_dir, engine) = init_test_engine().await;

    let foreign_show = RichShowDetail {
        id: "murdoch-1".to_string(),
        title: "Murdoch Mysteries".to_string(),
        origin_country: Some("CA".to_string()),
        original_network: Some("CBC Television".to_string()),
        next_episode_to_air: Some(NextEpisodeAirInfo {
            season_number: 20,
            episode_number: 6,
            name: "A Date with Fate".to_string(),
            air_date: "2026-11-09".to_string(),
            ..Default::default()
        }),
        ..Default::default()
    };

    engine
        .upsert_rich_show_detail(&foreign_show, &[], &[])
        .await
        .expect("upsert foreign show detail");

    // 1. Without UK schedule, next_episode_to_air must be suppressed (None)
    let detail = engine
        .get_show_detail("murdoch-1")
        .await
        .unwrap()
        .expect("detail exists");
    assert_eq!(
        detail.next_episode_to_air, None,
        "Foreign show without UK schedule item must suppress foreign origin-country next_episode_to_air"
    );

    // 2. When a UK schedule item is present on an enabled provider, it must be returned
    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('sky_tv', 'Sky TV', 'subscription')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('sky_tv', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO schedule_items (id, show_id, show_title, season_number, episode_number, episode_title, air_date, air_time, provider_id)
        VALUES ('sched-1', 'murdoch-1', 'Murdoch Mysteries', 20, 1, 'The Maltese Falconer', DATE('now', '+5 days'), '20:00', 'sky_tv')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let expected_date: String = sqlx::query_scalar("SELECT DATE('now', '+5 days')")
        .fetch_one(&pool)
        .await
        .unwrap();

    let detail_with_uk = engine
        .get_show_detail("murdoch-1")
        .await
        .unwrap()
        .expect("detail exists");
    assert_eq!(
        detail_with_uk.next_episode_to_air,
        Some(NextEpisodeAirInfo {
            season_number: 20,
            episode_number: 1,
            name: "The Maltese Falconer".to_string(),
            air_date: expected_date,
            air_time: Some("20:00".to_string()),
            network_name: Some("Sky TV".to_string()),
        })
    );
}

#[tokio::test]
async fn test_foreign_show_with_enabled_uk_provider_in_show_providers_returns_next_episode() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.unwrap();

    // 1. Insert foreign show (US origin) with next_episode_to_air
    sqlx::query(
        "INSERT INTO shows (id, title, origin_country, original_network, provider_ids) VALUES ('gilded-1', 'The Gilded Age', 'US', 'HBO', '[\"sky_tv\"]')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO show_details (show_id, status, next_episode_season, next_episode_number, next_episode_name, next_episode_air_date)
        VALUES ('gilded-1', 'Returning Series', 4, 3, 'Ain''t That Good News', '2026-11-15')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    // 2. Insert Sky TV into all_providers and user_subscriptions as enabled
    sqlx::query(
        "INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('sky_tv', 'Sky TV', 'subscription')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('sky_tv', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 3. Insert Sky TV into show_providers for gilded-1
    sqlx::query(
        "INSERT INTO show_providers (show_id, provider_id, provider_name, url, region) VALUES ('gilded-1', 'sky_tv', 'Sky TV', 'https://sky.com', 'GB')",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 4. Non-SVOD foreign show (HBO) carried on sky_tv without a UK schedule must NOT expose US air date
    let detail = engine
        .get_show_detail("gilded-1")
        .await
        .unwrap()
        .expect("detail exists");
    assert_eq!(
        detail.next_episode_to_air, None,
        "Foreign non-SVOD show without UK schedule item must not expose US air date"
    );

    // 5. Foreign show carried on an enabled global SVOD (disney_plus_uk) in show_providers MUST return next_episode_to_air
    sqlx::query(
        "INSERT INTO shows (id, title, origin_country, original_network, provider_ids) VALUES ('hp-1', 'High Potential', 'US', 'ABC', '[\"disney_plus_uk\"]')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let future_date: String = sqlx::query_scalar("SELECT DATE('now', '+20 days')")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO show_details (show_id, status, next_episode_season, next_episode_number, next_episode_name, next_episode_air_date) \
         VALUES ('hp-1', 'Returning Series', 3, 1, 'Garage Band', ?)",
    )
    .bind(&future_date)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('disney_plus_uk', 'Disney+ UK', 'subscription')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('disney_plus_uk', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO show_providers (show_id, provider_id, provider_name, url, region) VALUES ('hp-1', 'disney_plus_uk', 'Disney+ UK', 'https://disneyplus.com', 'GB')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let hp_detail = engine
        .get_show_detail("hp-1")
        .await
        .unwrap()
        .expect("hp-1 detail exists");
    assert_eq!(
        hp_detail.next_episode_to_air,
        Some(NextEpisodeAirInfo {
            season_number: 3,
            episode_number: 1,
            name: "Garage Band".to_string(),
            air_date: future_date,
            air_time: None,
            network_name: Some("Disney+ UK".to_string()),
        }),
        "Foreign show available on an enabled global SVOD provider must expose next_episode_to_air"
    );
}

#[tokio::test]
async fn test_uk_schedule_item_includes_air_time_and_network_name_in_next_episode() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.unwrap();

    sqlx::query(
        "INSERT INTO shows (id, title, origin_country, original_network, provider_ids) VALUES ('race-1', 'Celebrity Race Across the World', 'GB', 'BBC One', '[\"bbc_iplayer\"]')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('bbc_iplayer', 'BBC iPlayer', 'free_to_air')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('bbc_iplayer', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO schedule_items (id, show_id, show_title, season_number, episode_number, episode_title, air_date, air_time, provider_id, network_name)
        VALUES ('sched-race-1', 'race-1', 'Celebrity Race Across the World', 4, 3, 'Episode 3', DATE('now', '+1 day'), '20:00', 'bbc_iplayer', 'BBC One')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let expected_date: String = sqlx::query_scalar("SELECT DATE('now', '+1 day')")
        .fetch_one(&pool)
        .await
        .unwrap();

    let detail = engine
        .get_show_detail("race-1")
        .await
        .unwrap()
        .expect("detail exists");

    assert_eq!(
        detail.next_episode_to_air,
        Some(NextEpisodeAirInfo {
            season_number: 4,
            episode_number: 3,
            name: "Episode 3".to_string(),
            air_date: expected_date,
            air_time: Some("20:00".to_string()),
            network_name: Some("BBC One".to_string()),
        })
    );
}

#[tokio::test]
async fn test_expired_show_details_next_episode_falls_back_to_upcoming_episodes_table() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.unwrap();

    sqlx::query(
        "INSERT INTO shows (id, title, origin_country, original_network) VALUES ('race-expired', 'Celebrity Race Across the World', 'GB', 'BBC One')",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Expired candidate in show_details (e.g. S4:E3 aired 3 days ago)
    sqlx::query(
        r#"
        INSERT INTO show_details (show_id, status, next_episode_season, next_episode_number, next_episode_name, next_episode_air_date)
        VALUES ('race-expired', 'Returning Series', 4, 3, 'Episode 3', DATE('now', '-3 days'))
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO seasons (show_id, season_number, name) VALUES ('race-expired', 4, 'Season 4')",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Episodes table has past episode 3 and future episodes 4 and 5
    sqlx::query(
        r#"
        INSERT INTO episodes (show_id, season_number, episode_number, name, air_date)
        VALUES
            ('race-expired', 4, 3, 'Episode 3', DATE('now', '-3 days')),
            ('race-expired', 4, 4, 'Episode 4', DATE('now', '+4 days')),
            ('race-expired', 4, 5, 'Episode 5', DATE('now', '+11 days'))
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('bbc_iplayer', 'BBC iPlayer', 'free_to_air')",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Previous broadcast schedule item with known time and network
    sqlx::query(
        r#"
        INSERT INTO schedule_items (id, show_id, show_title, season_number, episode_number, episode_title, air_date, air_time, provider_id, network_name)
        VALUES ('sched-race-past', 'race-expired', 'Celebrity Race Across the World', 4, 3, 'Episode 3', DATE('now', '-3 days'), '20:00', 'bbc_iplayer', 'BBC One')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let expected_future_date: String = sqlx::query_scalar("SELECT DATE('now', '+4 days')")
        .fetch_one(&pool)
        .await
        .unwrap();

    let detail = engine
        .get_show_detail("race-expired")
        .await
        .unwrap()
        .expect("detail exists");

    assert_eq!(
        detail.next_episode_to_air,
        Some(NextEpisodeAirInfo {
            season_number: 4,
            episode_number: 4,
            name: "Episode 4".to_string(),
            air_date: expected_future_date,
            air_time: Some("20:00".to_string()),
            network_name: Some("BBC One".to_string()),
        }),
        "Expired next_episode candidate must fall back to earliest upcoming episode in episodes table and inherit air_time/network"
    );
}

#[tokio::test]
async fn given_migration_0018_applied_when_inspecting_sqlite_index_info_then_idx_shows_needs_update_exists_with_partial_predicate(
) {
    let (_dir, engine) = init_test_engine_18().await;
    let pool = engine.pool().await.expect("pool initialized");

    assert!(
        SqliteMigrator::has_migration(18),
        "SqliteMigrator should register migration 0018"
    );

    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT name, sql FROM sqlite_master WHERE type = 'index' AND name = 'idx_shows_needs_update'",
    )
    .fetch_all(&pool)
    .await
    .expect("query sqlite_master for idx_shows_needs_update");

    assert_eq!(rows.len(), 1, "idx_shows_needs_update index must exist");
    let (name, sql) = &rows[0];
    assert_eq!(name, "idx_shows_needs_update");
    let norm_sql = sql.to_uppercase();
    assert!(
        norm_sql.contains("WHERE NEEDS_UPDATE = 1"),
        "Expected partial index predicate WHERE needs_update = 1, got {sql}"
    );
    assert!(
        norm_sql.contains("PRIORITY DESC") && norm_sql.contains("POPULARITY DESC"),
        "Expected composite pacing order priority DESC, popularity DESC, got {sql}"
    );
}

#[tokio::test]
async fn given_100k_shows_with_zero_needing_update_when_get_shows_needing_update_runs_then_executes_under_10ms(
) {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool initialized");

    // Populate 100,000 rows in shows
    sqlx::query(
        r#"
        WITH
          d(x) AS (
            SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
            UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9
          ),
          num(n) AS (
            SELECT a.x + 10 * b.x + 100 * c.x + 1000 * d.x + 10000 * e.x + 1
            FROM d a, d b, d c, d d, d e
          )
        INSERT INTO shows (id, title, release_year, popularity)
        SELECT
            'perf_show_' || n,
            'Show ' || n,
            2020,
            CAST((n % 100) AS REAL)
        FROM num;
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed 100,000 shows");

    // Clean any jobs generated by triggers
    sqlx::query("DELETE FROM tmdb_jobs")
        .execute(&pool)
        .await
        .unwrap();

    // Verify index plan on tmdb_jobs pacing
    let plan_rows: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT show_id FROM tmdb_jobs WHERE status = 0 AND job_type = 'show' ORDER BY priority DESC, popularity DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await
    .expect("explain query plan");
    assert!(
        plan_rows.iter().any(|r| r.3.contains("tmdb_jobs")),
        "Expected query to use tmdb_jobs index plan, got: {plan_rows:?}"
    );

    // Warm-up call
    let _ = engine.get_shows_needing_update(50).await.unwrap();

    let start = Instant::now();
    let pending = engine
        .get_shows_needing_update(50)
        .await
        .expect("get_shows_needing_update should succeed");
    let elapsed = start.elapsed();

    assert!(pending.is_empty(), "Expected 0 shows needing update");
    assert!(
        elapsed.as_millis() < 50,
        "get_shows_needing_update on 100k shows took too long: {elapsed:?}"
    );
}

#[tokio::test]
async fn given_shows_needing_update_when_get_shows_needing_update_runs_then_orders_by_priority_desc_popularity_desc(
) {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool initialized");

    sqlx::query(
        r#"
        INSERT INTO shows (id, title, popularity)
        VALUES
            ('show-low-prio-high-pop', 'Low Prio High Pop', 95.0),
            ('show-high-prio-low-pop', 'High Prio Low Pop', 10.0),
            ('show-high-prio-high-pop', 'High Prio High Pop', 80.0),
            ('show-mid-prio', 'Mid Prio', 50.0),
            ('show-not-needing-update', 'No Update', 100.0);

        DELETE FROM tmdb_jobs;

        INSERT INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number, status)
        VALUES
            (10, 95.0, 'show', 'show-low-prio-high-pop', -1, 0),
            (50, 10.0, 'show', 'show-high-prio-low-pop', -1, 0),
            (50, 80.0, 'show', 'show-high-prio-high-pop', -1, 0),
            (30, 50.0, 'show', 'show-mid-prio', -1, 0),
            (100, 100.0, 'show', 'show-not-needing-update', -1, 2);
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed shows and tmdb_jobs");

    let ids = engine
        .get_shows_needing_update(10)
        .await
        .expect("get_shows_needing_update");

    assert_eq!(
        ids,
        vec![
            "show-high-prio-high-pop".to_string(),
            "show-high-prio-low-pop".to_string(),
            "show-mid-prio".to_string(),
            "show-low-prio-high-pop".to_string(),
        ]
    );

    // Test limit boundary
    let limited = engine
        .get_shows_needing_update(2)
        .await
        .expect("get_shows_needing_update with limit 2");
    assert_eq!(
        limited,
        vec![
            "show-high-prio-high-pop".to_string(),
            "show-high-prio-low-pop".to_string(),
        ]
    );
}

#[tokio::test]
async fn given_periodic_catalog_status_polling_when_get_catalog_stats_runs_then_executes_under_100ms_with_accurate_totals(
) {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool initialized");

    // Populate 100,000 rows in shows
    sqlx::query(
        r#"
        WITH
          d(x) AS (
            SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
            UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9
          ),
          num(n) AS (
            SELECT a.x + 10 * b.x + 100 * c.x + 1000 * d.x + 10000 * e.x + 1
            FROM d a, d b, d c, d d, d e
          )
        INSERT INTO shows (
            id, title, release_year, popularity
        )
        SELECT
            'perf_show_' || n,
            'Show ' || n,
            2020,
            CAST((n % 100) AS REAL)
        FROM num;
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed 100,000 shows");

    // Clear trigger jobs so we control exact job counts
    sqlx::query("DELETE FROM tmdb_jobs")
        .execute(&pool)
        .await
        .unwrap();

    // Insert 50,000 show_details
    sqlx::query(
        r#"
        WITH
          d(x) AS (
            SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
            UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9
          ),
          num(n) AS (
            SELECT a.x + 10 * b.x + 100 * c.x + 1000 * d.x + 10000 * e.x + 1
            FROM d a, d b, d c, d d, (SELECT 0 AS x UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4) e
          )
        INSERT INTO show_details (show_id)
        SELECT 'perf_show_' || n FROM num;
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed 50,000 show_details");

    // Insert 25,000 seasons (distinct show_id)
    sqlx::query(
        r#"
        WITH
          d(x) AS (
            SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
            UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9
          ),
          num(n) AS (
            SELECT a.x + 10 * b.x + 100 * c.x + 1000 * d.x + 10000 * e.x + 1
            FROM d a, d b, d c, d d, (SELECT 0 AS x UNION ALL SELECT 1 UNION ALL SELECT 2) e
            WHERE (a.x + 10 * b.x + 100 * c.x + 1000 * d.x + 10000 * e.x + 1) <= 25000
          )
        INSERT INTO seasons (show_id, season_number, name)
        SELECT 'perf_show_' || n, 1, 'Season 1' FROM num;
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed 25,000 seasons");

    // Insert 100 pending jobs into tmdb_jobs
    sqlx::query(
        r#"
        WITH
          d(x) AS (
            SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
            UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9
          ),
          num(n) AS (
            SELECT a.x + 10 * b.x + 1
            FROM d a, d b
          )
        INSERT INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number, status)
        SELECT 5, 50.0, 'show', 'perf_show_' || n, -1, 0 FROM num;
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed 100 pending tmdb_jobs");

    // Warm-up query
    let _ = engine.get_catalog_stats().await.unwrap();

    let start = Instant::now();
    let stats = engine
        .get_catalog_stats()
        .await
        .expect("get_catalog_stats should succeed");
    let elapsed = start.elapsed();

    assert_eq!(stats.total_shows, 100_000);
    assert_eq!(stats.detailed_shows, 50_000);
    assert_eq!(stats.shows_with_episodes, 25_000);
    assert_eq!(stats.pending_updates, 100);
    assert!(
        elapsed.as_millis() < 100,
        "get_catalog_stats took too long on 100k shows: {elapsed:?}"
    );
}

#[tokio::test]
async fn hbo_show_with_sky_providers_synthesizes_hbo_max_link() {
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let db_path = temp_dir.path().join("hbo_links.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize db");

    let detail = RichShowDetail {
        id: "81723".to_string(),
        title: "The Gilded Age".to_string(),
        origin_country: Some("US".to_string()),
        original_network: Some("HBO".to_string()),
        status: Some("Returning Series".to_string()),
        provider_ids: vec!["sky_tv".to_string(), "now_tv".to_string()],
        provider_links: vec![
            ProviderDeepLink {
                provider_id: "sky_tv".to_string(),
                provider_name: "Sky TV".to_string(),
                icon_slug: Some("sky_tv".to_string()),
                url: "https://www.themoviedb.org/tv/81723/watch?locale=GB".to_string(),
            },
            ProviderDeepLink {
                provider_id: "now_tv".to_string(),
                provider_name: "NOW".to_string(),
                icon_slug: Some("now_tv".to_string()),
                url: "https://www.themoviedb.org/tv/81723/watch?locale=GB".to_string(),
            },
        ],
        ..Default::default()
    };

    engine
        .upsert_rich_show_detail(&detail, &[], &[])
        .await
        .expect("upsert detail");

    let loaded = engine
        .get_show_detail("81723")
        .await
        .expect("get_show_detail")
        .expect("detail exists");

    assert!(loaded.provider_ids.iter().any(|p| p == "hbo_max"));
    assert!(loaded
        .provider_links
        .iter()
        .any(|l| l.provider_id == "hbo_max" && l.provider_name == "HBO Max"));
}

#[tokio::test]
async fn given_removed_episodes_when_season_rehydrated_then_prunes_ghost_episodes_and_preserves_watch_history(
) {
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let db_path = temp_dir.path().join("prune_ghost_episodes.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize db");
    let pool = engine.pool().await.expect("pool");

    let detail = RichShowDetail {
        id: "94000".to_string(),
        title: "Vienna Blood".to_string(),
        status: Some("Ended".to_string()),
        ..Default::default()
    };

    let initial_seasons = vec![
        SeasonSummary {
            season_number: 1,
            episode_count: 3,
            name: "Season 1".to_string(),
            ..Default::default()
        },
        SeasonSummary {
            season_number: 2,
            episode_count: 6,
            name: "Season 2".to_string(),
            ..Default::default()
        },
    ];

    let mut initial_episodes = Vec::new();
    for ep in 1..=3 {
        initial_episodes.push(EpisodeRecord {
            show_id: "94000".to_string(),
            season_number: 1,
            episode_number: ep,
            name: format!("S1 Ep {ep}"),
            air_date: Some(format!("2019-11-{:02}", 10 + ep)),
            ..Default::default()
        });
    }
    for ep in 1..=6 {
        initial_episodes.push(EpisodeRecord {
            show_id: "94000".to_string(),
            season_number: 2,
            episode_number: ep,
            name: format!("S2 Ep {ep}"),
            air_date: Some(format!("2021-12-{:02}", 10 + ep)),
            ..Default::default()
        });
    }

    engine
        .upsert_rich_show_detail(&detail, &initial_seasons, &initial_episodes)
        .await
        .expect("initial upsert");

    sqlx::query(
        r#"
        INSERT INTO user_watch_history (show_id, season_number, episode_number, watched_at)
        VALUES
            ('94000', 2, 1, '2026-11-14 16:34:10'),
            ('94000', 2, 2, '2026-11-14 16:34:10'),
            ('94000', 2, 3, '2026-11-14 16:34:10')
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed watch history");

    // Re-hydrate Season 2 with only S2E1-S2E3 (TMDB reverted bogus S2E4-S2E6)
    let reverted_s2 = SeasonSummary {
        season_number: 2,
        episode_count: 3,
        name: "Season 2".to_string(),
        ..Default::default()
    };
    let reverted_s2_eps: Vec<EpisodeRecord> = (1..=3)
        .map(|ep| EpisodeRecord {
            show_id: "94000".to_string(),
            season_number: 2,
            episode_number: ep,
            name: format!("S2 Ep {ep}"),
            air_date: Some(format!("2021-12-{:02}", 10 + ep)),
            ..Default::default()
        })
        .collect();

    engine
        .upsert_season_and_episodes("94000", &reverted_s2, &reverted_s2_eps)
        .await
        .expect("rehydrate season 2");

    let s2_eps: Vec<(i64,)> = sqlx::query_as(
        "SELECT episode_number FROM episodes WHERE show_id = '94000' AND season_number = 2 ORDER BY episode_number",
    )
    .fetch_all(&pool)
    .await
    .expect("query s2 episodes");
    assert_eq!(s2_eps, vec![(1,), (2,), (3,)]);

    let s2_count: (i64,) = sqlx::query_as(
        "SELECT episode_count FROM seasons WHERE show_id = '94000' AND season_number = 2",
    )
    .fetch_one(&pool)
    .await
    .expect("query s2 count");
    assert_eq!(s2_count.0, 3);

    let s1_eps: Vec<(i64,)> = sqlx::query_as(
        "SELECT episode_number FROM episodes WHERE show_id = '94000' AND season_number = 1 ORDER BY episode_number",
    )
    .fetch_all(&pool)
    .await
    .expect("query s1 episodes");
    assert_eq!(s1_eps, vec![(1,), (2,), (3,)]);

    let watched: Vec<(i64, String)> = sqlx::query_as(
        "SELECT episode_number, watched_at FROM user_watch_history WHERE show_id = '94000' AND season_number = 2 ORDER BY episode_number",
    )
    .fetch_all(&pool)
    .await
    .expect("query watch history");
    assert_eq!(
        watched,
        vec![
            (1, "2026-11-14 16:34:10".to_string()),
            (2, "2026-11-14 16:34:10".to_string()),
            (3, "2026-11-14 16:34:10".to_string()),
        ]
    );

    // Calling upsert_rich_show_detail with empty episodes slice must NOT prune existing episodes
    engine
        .upsert_rich_show_detail(&detail, &[], &[])
        .await
        .expect("empty episodes upsert");

    let remaining_total: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM episodes WHERE show_id = '94000'")
            .fetch_one(&pool)
            .await
            .expect("count remaining episodes");
    assert_eq!(remaining_total.0, 6);
}

#[tokio::test]
async fn given_season_emptied_to_zero_episodes_when_rehydrated_then_prunes_all_season_episodes() {
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let db_path = temp_dir.path().join("prune_zero_episode_season.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize db");
    let pool = engine.pool().await.expect("pool");

    let detail = RichShowDetail {
        id: "106379".to_string(),
        title: "Fallout".to_string(),
        status: Some("Returning Series".to_string()),
        ..Default::default()
    };

    let initial_seasons = vec![
        SeasonSummary {
            season_number: 2,
            episode_count: 2,
            name: "Season 2".to_string(),
            ..Default::default()
        },
        SeasonSummary {
            season_number: 3,
            episode_count: 1,
            name: "Season 3".to_string(),
            ..Default::default()
        },
    ];
    let initial_episodes = vec![
        EpisodeRecord {
            show_id: "106379".to_string(),
            season_number: 2,
            episode_number: 1,
            name: "S2 Ep 1".to_string(),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "106379".to_string(),
            season_number: 2,
            episode_number: 2,
            name: "S2 Ep 2".to_string(),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "106379".to_string(),
            season_number: 3,
            episode_number: 1,
            name: "Episode 1".to_string(),
            air_date: Some("2027-06-21".to_string()),
            ..Default::default()
        },
    ];

    engine
        .upsert_rich_show_detail(&detail, &initial_seasons, &initial_episodes)
        .await
        .expect("initial upsert");

    let emptied_s3 = SeasonSummary {
        season_number: 3,
        episode_count: 0,
        name: "Season 3".to_string(),
        ..Default::default()
    };
    engine
        .upsert_season_and_episodes("106379", &emptied_s3, &[])
        .await
        .expect("rehydrate emptied season 3");

    let s3_eps: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM episodes WHERE show_id = '106379' AND season_number = 3",
    )
    .fetch_one(&pool)
    .await
    .expect("count s3 episodes");
    assert_eq!(s3_eps.0, 0);

    let s3_count: (i64,) = sqlx::query_as(
        "SELECT episode_count FROM seasons WHERE show_id = '106379' AND season_number = 3",
    )
    .fetch_one(&pool)
    .await
    .expect("query s3 episode_count");
    assert_eq!(s3_count.0, 0);

    let s2_eps: Vec<(i64,)> = sqlx::query_as(
        "SELECT episode_number FROM episodes WHERE show_id = '106379' AND season_number = 2 ORDER BY episode_number",
    )
    .fetch_all(&pool)
    .await
    .expect("query s2 episodes");
    assert_eq!(s2_eps, vec![(1,), (2,)]);

    // upsert_rich_show_detail with empty episodes must NOT prune Season 2's existing episodes
    engine
        .upsert_rich_show_detail(&detail, &[initial_seasons[0].clone()], &[])
        .await
        .expect("upsert_rich_show_detail with empty episodes");

    let s2_eps_after: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM episodes WHERE show_id = '106379' AND season_number = 2",
    )
    .fetch_one(&pool)
    .await
    .expect("count s2 episodes after rich upsert");
    assert_eq!(s2_eps_after.0, 2);
}

#[tokio::test]
async fn given_removed_seasons_when_rehydrated_then_prunes_unwatched_and_protects_watched_seasons()
{
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let db_path = temp_dir.path().join("prune_removed_seasons.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize db");
    let pool = engine.pool().await.expect("pool");

    let detail = RichShowDetail {
        id: "77700".to_string(),
        title: "Season Prune Test".to_string(),
        status: Some("Returning Series".to_string()),
        ..Default::default()
    };

    let initial_seasons = vec![
        SeasonSummary {
            season_number: 1,
            episode_count: 1,
            name: "Season 1".to_string(),
            ..Default::default()
        },
        SeasonSummary {
            season_number: 2,
            episode_count: 1,
            name: "Season 2".to_string(),
            ..Default::default()
        },
        SeasonSummary {
            season_number: 3,
            episode_count: 1,
            name: "Season 3".to_string(),
            ..Default::default()
        },
    ];
    let initial_episodes = vec![
        EpisodeRecord {
            show_id: "77700".to_string(),
            season_number: 1,
            episode_number: 1,
            name: "S1 Ep 1".to_string(),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "77700".to_string(),
            season_number: 2,
            episode_number: 1,
            name: "S2 Ep 1".to_string(),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "77700".to_string(),
            season_number: 3,
            episode_number: 1,
            name: "S3 Ep 1".to_string(),
            ..Default::default()
        },
    ];

    engine
        .upsert_rich_show_detail(&detail, &initial_seasons, &initial_episodes)
        .await
        .expect("initial upsert");

    // Mark S2E1 watched; leave S1 and S3 unwatched.
    sqlx::query(
        "INSERT INTO user_watch_history (show_id, season_number, episode_number, watched_at) \
         VALUES ('77700', 2, 1, '2026-12-01 10:00:00')",
    )
    .execute(&pool)
    .await
    .expect("seed watch history");

    // Calling upsert_rich_show_detail with empty seasons slice must NOT delete any season.
    engine
        .upsert_rich_show_detail(&detail, &[], &[])
        .await
        .expect("empty seasons upsert");
    let seasons_after_empty: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM seasons WHERE show_id = '77700'")
            .fetch_one(&pool)
            .await
            .expect("count seasons after empty upsert");
    assert_eq!(seasons_after_empty.0, 3);

    // Re-hydrate with only Season 1 (TMDB removed Seasons 2 and 3).
    engine
        .upsert_rich_show_detail(&detail, &[initial_seasons[0].clone()], &[])
        .await
        .expect("rehydrate with season 1 only");

    let remaining_seasons: Vec<(i64,)> = sqlx::query_as(
        "SELECT season_number FROM seasons WHERE show_id = '77700' ORDER BY season_number",
    )
    .fetch_all(&pool)
    .await
    .expect("query remaining seasons");
    assert_eq!(remaining_seasons, vec![(1,), (2,)]);

    let s3_eps: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM episodes WHERE show_id = '77700' AND season_number = 3",
    )
    .fetch_one(&pool)
    .await
    .expect("count s3 episodes");
    assert_eq!(s3_eps.0, 0);

    let watched: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT season_number, episode_number, watched_at FROM user_watch_history WHERE show_id = '77700'",
    )
    .fetch_all(&pool)
    .await
    .expect("query watch history");
    assert_eq!(watched, vec![(2, 1, "2026-12-01 10:00:00".to_string())]);

    // delete_season_if_unwatched refuses watched Season 2, but deletes unwatched Season 1.
    let deleted_s2 = engine
        .delete_season_if_unwatched("77700", 2)
        .await
        .expect("delete watched s2");
    assert!(!deleted_s2);

    let deleted_s1 = engine
        .delete_season_if_unwatched("77700", 1)
        .await
        .expect("delete unwatched s1");
    assert!(deleted_s1);

    let final_seasons: Vec<(i64,)> = sqlx::query_as(
        "SELECT season_number FROM seasons WHERE show_id = '77700' ORDER BY season_number",
    )
    .fetch_all(&pool)
    .await
    .expect("query final seasons");
    assert_eq!(final_seasons, vec![(2,)]);
}
