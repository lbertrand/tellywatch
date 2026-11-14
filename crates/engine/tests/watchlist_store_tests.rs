use engine::sqlite::SqliteEngine;
use engine::traits::{StorageEngine, WatchlistStore};
use shared::models::{EngineError, EpisodeRecord, EpisodeSyncStatus, SeasonSummary};
use tempfile::tempdir;

async fn create_test_engine() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("test_watchlist.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");
    (dir, engine)
}

#[tokio::test]
async fn test_migration_0016_creates_tables_and_indexes() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.expect("Pool should be initialized");

    // 1. Verify tables exist
    let tables: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type='table' AND name IN ('watchlist', 'seasons', 'episodes', 'user_watch_history')"
    )
    .fetch_all(&pool)
    .await
    .expect("Query tables");
    let table_names: Vec<String> = tables.into_iter().map(|(n,)| n).collect();
    assert!(
        table_names.contains(&"watchlist".to_string()),
        "missing watchlist table"
    );
    assert!(
        table_names.contains(&"seasons".to_string()),
        "missing seasons table"
    );
    assert!(
        table_names.contains(&"episodes".to_string()),
        "missing episodes table"
    );
    assert!(
        table_names.contains(&"user_watch_history".to_string()),
        "missing user_watch_history table"
    );

    // 2. Verify shows has episodes_status column
    let columns: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(shows)")
            .fetch_all(&pool)
            .await
            .expect("PRAGMA table_info");
    let has_episodes_status = columns.iter().any(|c| c.1 == "episodes_status");
    assert!(
        has_episodes_status,
        "shows table should have episodes_status column"
    );

    // 3. Verify idx_shows_episodes_pacing index exists on (episodes_status, popularity DESC)
    let idx_info: Vec<(i64, i64, Option<String>)> = sqlx::query_as(
        "SELECT seqno, cid, name FROM pragma_index_info('idx_shows_episodes_pacing') ORDER BY seqno"
    )
    .fetch_all(&pool)
    .await
    .expect("pragma_index_info");
    assert!(
        !idx_info.is_empty(),
        "idx_shows_episodes_pacing index must exist"
    );
    let indexed_cols: Vec<Option<String>> = idx_info.into_iter().map(|i| i.2).collect();
    assert_eq!(
        indexed_cols,
        vec![
            Some("episodes_status".to_string()),
            Some("popularity".to_string())
        ]
    );
}

#[tokio::test]
async fn test_watchlist_add_remove_is_in() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.unwrap();

    // Insert a show into shows table first for foreign key integrity
    sqlx::query("INSERT INTO shows (id, title, popularity) VALUES ('show-1', 'Doctor Who', 95.0)")
        .execute(&pool)
        .await
        .unwrap();

    // GIVEN empty watchlist
    assert!(!engine.is_in_watchlist("show-1").await.unwrap());

    // WHEN add_to_watchlist is called
    engine.add_to_watchlist("show-1").await.unwrap();

    // THEN show is in watchlist
    assert!(engine.is_in_watchlist("show-1").await.unwrap());

    // Duplicate add should be idempotent
    engine.add_to_watchlist("show-1").await.unwrap();
    assert!(engine.is_in_watchlist("show-1").await.unwrap());

    // WHEN remove_from_watchlist is called
    engine.remove_from_watchlist("show-1").await.unwrap();

    // THEN show is no longer in watchlist
    assert!(!engine.is_in_watchlist("show-1").await.unwrap());
}

#[tokio::test]
async fn test_get_shows_missing_episodes() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.unwrap();

    // Insert shows with varying episodes_status and popularity
    // episodes_status: 0 = Pending, 1 = Completed
    sqlx::query("INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('s1', 'Show 1', 10.0, 0)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('s2', 'Show 2', 50.0, 0)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('s3', 'Show 3', 30.0, 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('s4', 'Show 4', 70.0, 0)")
        .execute(&pool)
        .await
        .unwrap();

    // Query missing episodes with limit 2
    let missing = engine.get_shows_missing_episodes(2).await.unwrap();
    // Expected order by popularity DESC: s4 (70.0), s2 (50.0)
    assert_eq!(missing, vec!["s4".to_string(), "s2".to_string()]);

    // Query missing episodes with limit 10
    let all_missing = engine.get_shows_missing_episodes(10).await.unwrap();
    assert_eq!(
        all_missing,
        vec!["s4".to_string(), "s2".to_string(), "s1".to_string()]
    );
}

#[tokio::test]
async fn test_upsert_seasons_and_episodes_bulk() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.unwrap();

    sqlx::query("INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('show-10', 'Sherlock', 80.0, 0)")
        .execute(&pool)
        .await
        .unwrap();

    let seasons = vec![
        SeasonSummary {
            season_number: 1,
            episode_count: 3,
            name: "Series 1".to_string(),
            ..Default::default()
        },
        SeasonSummary {
            season_number: 2,
            episode_count: 3,
            name: "Series 2".to_string(),
            ..Default::default()
        },
    ];

    let episodes = vec![
        EpisodeRecord {
            show_id: "show-10".to_string(),
            season_number: 1,
            episode_number: 1,
            name: "A Study in Pink".to_string(),
            air_date: Some("2010-07-25".to_string()),
            overview: Some("Pink cabbie".to_string()),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-10".to_string(),
            season_number: 1,
            episode_number: 2,
            name: "The Blind Banker".to_string(),
            air_date: Some("2010-08-01".to_string()),
            overview: Some("Cipher puzzle".to_string()),
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-10".to_string(),
            season_number: 1,
            episode_number: 3,
            name: "The Great Game".to_string(),
            air_date: Some("2010-08-08".to_string()),
            overview: Some("Moriarty arrives".to_string()),
            ..Default::default()
        },
    ];

    engine
        .upsert_seasons_and_episodes_bulk("show-10", &seasons, &episodes)
        .await
        .unwrap();

    // Verify episodes_status is now Completed (2)
    let status_row: (i64,) =
        sqlx::query_as("SELECT episodes_status FROM shows WHERE id = 'show-10'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status_row.0, EpisodeSyncStatus::Completed.as_db_value());

    // Verify seasons count and episode count
    let s_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM seasons WHERE show_id = 'show-10'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(s_count.0, 2);

    let ep_count: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM episodes WHERE show_id = 'show-10'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ep_count.0, 3);
}

#[tokio::test]
async fn test_set_episode_watched_and_reset_progress() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.unwrap();

    sqlx::query("INSERT INTO shows (id, title, popularity) VALUES ('show-20', 'Luther', 75.0)")
        .execute(&pool)
        .await
        .unwrap();

    let seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 2,
        name: "Series 1".to_string(),
        ..Default::default()
    }];
    let episodes = vec![
        EpisodeRecord {
            show_id: "show-20".to_string(),
            season_number: 1,
            episode_number: 1,
            name: "Episode 1".to_string(),
            air_date: None,
            overview: None,
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-20".to_string(),
            season_number: 1,
            episode_number: 2,
            name: "Episode 2".to_string(),
            air_date: None,
            overview: None,
            ..Default::default()
        },
    ];
    engine
        .upsert_seasons_and_episodes_bulk("show-20", &seasons, &episodes)
        .await
        .unwrap();

    // Initial progress
    let p0 = engine.get_show_progress("show-20").await.unwrap().unwrap();
    assert_eq!(p0.total_episodes, 2);
    assert_eq!(p0.watched_episodes, 0);
    assert_eq!(p0.percentage, 0.0);
    assert!(!p0.is_completed);
    assert_eq!(p0.up_next.as_ref().unwrap().episode_number, 1);

    // WHEN set episode 1 watched
    engine
        .set_episode_watched("show-20", 1, 1, true)
        .await
        .unwrap();

    let p1 = engine.get_show_progress("show-20").await.unwrap().unwrap();
    assert_eq!(p1.watched_episodes, 1);
    assert_eq!(p1.percentage, 50.0);
    assert!(!p1.is_completed);
    assert_eq!(p1.up_next.as_ref().unwrap().episode_number, 2);

    // WHEN set episode 1 unwatched
    engine
        .set_episode_watched("show-20", 1, 1, false)
        .await
        .unwrap();
    let p_unwatched = engine.get_show_progress("show-20").await.unwrap().unwrap();
    assert_eq!(p_unwatched.watched_episodes, 0);

    // Re-watch and then reset
    engine
        .set_episode_watched("show-20", 1, 1, true)
        .await
        .unwrap();
    engine.reset_show_progress("show-20").await.unwrap();
    let p_reset = engine.get_show_progress("show-20").await.unwrap().unwrap();
    assert_eq!(p_reset.watched_episodes, 0);
}

#[tokio::test]
async fn test_set_season_watched() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.unwrap();

    sqlx::query(
        "INSERT INTO shows (id, title, popularity) VALUES ('show-30', 'Broadchurch', 85.0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 6,
        name: "Series 1".to_string(),
        ..Default::default()
    }];
    let mut episodes = Vec::new();
    for i in 1..=6 {
        episodes.push(EpisodeRecord {
            show_id: "show-30".to_string(),
            season_number: 1,
            episode_number: i,
            name: format!("Episode {i}"),
            air_date: None,
            overview: None,
            ..Default::default()
        });
    }
    engine
        .upsert_seasons_and_episodes_bulk("show-30", &seasons, &episodes)
        .await
        .unwrap();

    // Mark entire season 1 watched
    engine.set_season_watched("show-30", 1, true).await.unwrap();

    let progress = engine.get_show_progress("show-30").await.unwrap().unwrap();
    assert_eq!(progress.total_episodes, 6);
    assert_eq!(progress.watched_episodes, 6);
    assert_eq!(progress.percentage, 100.0);
    assert!(progress.is_completed);
    assert!(progress.up_next.is_none());

    // Mark entire season 1 unwatched
    engine
        .set_season_watched("show-30", 1, false)
        .await
        .unwrap();
    let progress_unwatched = engine.get_show_progress("show-30").await.unwrap().unwrap();
    assert_eq!(progress_unwatched.watched_episodes, 0);
    assert_eq!(progress_unwatched.percentage, 0.0);
    assert!(!progress_unwatched.is_completed);
}

#[tokio::test]
async fn test_get_watchlist_entries() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.unwrap();

    sqlx::query("INSERT INTO shows (id, title, poster_url, popularity) VALUES ('show-40', 'Line of Duty', 'http://poster.jpg', 90.0)")
        .execute(&pool)
        .await
        .unwrap();

    engine.add_to_watchlist("show-40").await.unwrap();

    let seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 1,
        name: "Series 1".to_string(),
        ..Default::default()
    }];
    let episodes = vec![EpisodeRecord {
        show_id: "show-40".to_string(),
        season_number: 1,
        episode_number: 1,
        name: "Pilot".to_string(),
        air_date: None,
        overview: None,
        ..Default::default()
    }];
    engine
        .upsert_seasons_and_episodes_bulk("show-40", &seasons, &episodes)
        .await
        .unwrap();

    let watchlist = engine.get_watchlist().await.unwrap();
    assert_eq!(watchlist.len(), 1);
    assert_eq!(watchlist[0].show_id, "show-40");
    assert_eq!(watchlist[0].title, "Line of Duty");
    assert_eq!(
        watchlist[0].poster_url,
        Some("http://poster.jpg".to_string())
    );
    assert!(watchlist[0].in_watchlist);
    assert_eq!(watchlist[0].progress.total_episodes, 1);
    assert_eq!(watchlist[0].progress.watched_episodes, 0);
}

#[tokio::test]
async fn test_mark_episodes_status() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.unwrap();

    sqlx::query("INSERT INTO shows (id, title, episodes_status) VALUES ('show-50', 'Luther', 0)")
        .execute(&pool)
        .await
        .unwrap();

    // Verify initial status is Pending
    let missing = engine.get_shows_missing_episodes(10).await.unwrap();
    assert!(missing.contains(&"show-50".to_string()));

    // Mark status as Completed
    engine
        .mark_episodes_status("show-50", EpisodeSyncStatus::Completed)
        .await
        .unwrap();
    let row_completed: (i64,) =
        sqlx::query_as("SELECT episodes_status FROM shows WHERE id = 'show-50'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(row_completed.0, EpisodeSyncStatus::Completed.as_db_value());

    // Mark status as Unavailable
    engine
        .mark_episodes_status("show-50", EpisodeSyncStatus::Unavailable)
        .await
        .unwrap();
    let row_unavail: (i64,) =
        sqlx::query_as("SELECT episodes_status FROM shows WHERE id = 'show-50'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(row_unavail.0, EpisodeSyncStatus::Unavailable.as_db_value());

    // Now it should no longer be missing
    let missing_after = engine.get_shows_missing_episodes(10).await.unwrap();
    assert!(!missing_after.contains(&"show-50".to_string()));
}

#[tokio::test]
async fn test_watchlist_store_uninitialized_pool_returns_connection_failed() {
    let uninit_engine = SqliteEngine::new("uninitialized.db");

    assert!(matches!(
        uninit_engine.get_watchlist().await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine.add_to_watchlist("show-1").await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine.remove_from_watchlist("show-1").await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine.is_in_watchlist("show-1").await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine.get_show_progress("show-1").await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine
            .set_episode_watched("show-1", 1, 1, true)
            .await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine.set_season_watched("show-1", 1, true).await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine.reset_show_progress("show-1").await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine.get_shows_missing_episodes(10).await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine
            .upsert_seasons_and_episodes_bulk("show-1", &[], &[])
            .await,
        Err(EngineError::ConnectionFailed(_))
    ));
    assert!(matches!(
        uninit_engine
            .mark_episodes_status("show-1", EpisodeSyncStatus::Completed)
            .await,
        Err(EngineError::ConnectionFailed(_))
    ));
}

#[tokio::test]
async fn test_air_dates_use_only_accessible_providers() {
    let (_dir, engine) = create_test_engine().await;
    let pool = engine.pool().await.expect("Pool should be initialized");

    // 1. Insert show with two UK providers: sky_tv and now_tv
    sqlx::query(
        "INSERT INTO shows (id, title, origin_country, provider_ids) VALUES ('dead-city', 'The Walking Dead: Dead City', 'US', '[\"sky_tv\", \"now_tv\"]')"
    )
    .execute(&pool)
    .await
    .expect("insert show");

    // 2. Insert season and episode
    let seasons = vec![SeasonSummary {
        season_number: 2,
        name: "Season 2".to_string(),
        episode_count: 1,
        overview: None,
        poster_url: None,
    }];
    let episodes = vec![EpisodeRecord {
        show_id: "dead-city".to_string(),
        season_number: 2,
        episode_number: 1,
        name: "Episode 1".to_string(),
        air_date: Some("2026-11-10".to_string()),
        overview: None,
        still_path: None,
        runtime: None,
    }];
    engine
        .upsert_seasons_and_episodes_bulk("dead-city", &seasons, &episodes)
        .await
        .expect("upsert seasons and episodes");

    // 3. Insert schedule items: Now airs on 2026-11-10, Sky TV airs on 2026-11-25
    sqlx::query(
        r#"
        INSERT INTO schedule_items (id, show_id, show_title, episode_title, season_number, episode_number, air_date, air_time, provider_id)
        VALUES
            ('sched-now', 'dead-city', 'The Walking Dead: Dead City', 'Episode 1', 2, 1, '2026-11-10', '21:00', 'now_tv'),
            ('sched-sky', 'dead-city', 'The Walking Dead: Dead City', 'Episode 1', 2, 1, '2026-11-25', '21:00', 'sky_tv')
        "#
    )
    .execute(&pool)
    .await
    .expect("insert schedule items");

    // 4. Configure subscriptions: sky_tv enabled (1), now_tv disabled (0)
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('sky_tv', 1)",
    )
    .execute(&pool)
    .await
    .expect("enable sky_tv");
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('now_tv', 0)",
    )
    .execute(&pool)
    .await
    .expect("disable now_tv");

    // 5. Verify get_show_seasons uses the accessible provider's air date (2026-11-25 from Sky TV, not 2026-11-10 from Now)
    let seasons_detail = engine.get_show_seasons("dead-city").await.expect("seasons");
    assert_eq!(seasons_detail.len(), 1);
    assert_eq!(seasons_detail[0].episodes.len(), 1);
    assert_eq!(
        seasons_detail[0].episodes[0].air_date,
        Some("2026-11-25".to_string()),
        "Must use air date from the accessible provider (sky_tv), not now_tv"
    );

    // 6. Verify get_show_progress reflects the accessible provider's air date
    let progress = engine
        .get_show_progress("dead-city")
        .await
        .expect("progress")
        .expect("has progress");
    let up_next = progress.up_next.expect("has up_next");
    assert_eq!(
        up_next.air_date,
        Some("2026-11-25".to_string()),
        "UpNext episode must reflect accessible provider air date"
    );

    // 7. Disable sky_tv as well: Now user has NO accessible provider for this schedule item
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('sky_tv', 0)",
    )
    .execute(&pool)
    .await
    .expect("disable sky_tv");

    let seasons_inaccessible = engine.get_show_seasons("dead-city").await.expect("seasons");
    assert_eq!(
        seasons_inaccessible[0].episodes[0].air_date, None,
        "Episode scheduled only on inaccessible providers must have air_date filtered to None"
    );
}
