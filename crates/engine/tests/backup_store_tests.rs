use engine::{
    CatalogStore, ConfigStore, FsConfigStore, ShowDetailStore, SqliteEngine, StorageEngine,
    SubscriptionStore, UserBackupStore, WatchlistStore,
};
use flate2::write::GzEncoder;
use flate2::Compression;
use shared::models::{
    BackupSubscriptionEntry, BackupWatchedEpisode, EpisodeRecord, GoogleDriveConfig,
    RichShowDetail, SeasonSummary, ShowSearchResult, USER_BACKUP_SCHEMA_VERSION,
};
use std::io::Write;
use std::sync::Arc;
use tempfile::TempDir;

#[tokio::test]
async fn fs_config_store_persists_google_drive_section_and_keeps_backwards_compatibility() {
    let dir = TempDir::new().unwrap();
    let cfg_path = dir.path().join("tellywatch.toml");

    // 1. Existing legacy TOML without [google_drive] loads cleanly with defaults.
    tokio::fs::write(
        &cfg_path,
        "tmdb_api_key = \"legacy_tmdb_key\"\nregion = \"GB\"\n",
    )
    .await
    .unwrap();

    let store = FsConfigStore::with_path(&cfg_path);
    assert_eq!(
        store.get_tmdb_api_key().await.unwrap().as_deref(),
        Some("legacy_tmdb_key")
    );
    let initial = store.get_google_drive_config().await.unwrap();
    assert!(!initial.is_connected());
    assert!(initial.auto_sync_enabled);
    assert!(initial.daily_db_snapshot_enabled);

    // 2. Writing [google_drive] preserves tmdb_api_key and region via atomic write.
    let updated = GoogleDriveConfig {
        client_id: Some("client-id-123".to_string()),
        client_secret: Some("client-secret-xyz".to_string()),
        refresh_token: Some("refresh-tok-abc".to_string()),
        account_email: Some("owner@example.com".to_string()),
        drive_folder_id: Some("folder-01".to_string()),
        drive_user_file_id: Some("file-json-01".to_string()),
        drive_db_file_id: Some("file-db-01".to_string()),
        last_user_synced_at: Some("2026-11-18T21:20:00Z".to_string()),
        last_user_show_count: Some(5),
        last_user_episode_count: Some(42),
        last_user_payload_bytes: Some(2048),
        last_db_synced_at: Some("2026-11-18T04:15:00Z".to_string()),
        last_db_snapshot_bytes: Some(12_345_678),
        auto_sync_enabled: true,
        daily_db_snapshot_enabled: false,
    };
    store.set_google_drive_config(&updated).await.unwrap();

    let reloaded = FsConfigStore::with_path(&cfg_path);
    assert_eq!(
        reloaded.get_tmdb_api_key().await.unwrap().as_deref(),
        Some("legacy_tmdb_key")
    );
    assert_eq!(reloaded.get_google_drive_config().await.unwrap(), updated);
}

#[tokio::test]
async fn tier1_export_and_blank_db_import_preserve_fks_exclude_specials_and_queue_priority_100() {
    let dir = TempDir::new().unwrap();
    let src_engine = SqliteEngine::new(dir.path().join("src.db"));
    src_engine.initialize().await.unwrap();

    // Seed show + details + season 0 (special) + season 1 + watchlist + watch history + subscription
    src_engine
        .upsert_shows(&[ShowSearchResult {
            id: "1399".to_string(),
            title: "Game of Thrones".to_string(),
            release_year: Some(2011),
            overview: Some("Seven kingdoms.".to_string()),
            poster_url: Some("/got.jpg".to_string()),
            provider_ids: vec!["sky_tv".to_string()],
            popularity: Some(100.0),
            imdb_id: None,
            tvdb_id: None,
        }])
        .await
        .unwrap();

    let detail = RichShowDetail {
        id: "1399".to_string(),
        title: "Game of Thrones".to_string(),
        original_title: Some("Game of Thrones".to_string()),
        origin_country: Some("US".to_string()),
        original_network: Some("HBO".to_string()),
        release_year: Some(2011),
        poster_url: Some("/got.jpg".to_string()),
        backdrop_url: Some("/got-bg.jpg".to_string()),
        status: Some("Ended".to_string()),
        is_hydrated: true,
        ..Default::default()
    };
    let seasons = vec![
        SeasonSummary {
            season_number: 0,
            episode_count: 1,
            name: "Specials".to_string(),
            poster_url: None,
            overview: None,
        },
        SeasonSummary {
            season_number: 1,
            episode_count: 2,
            name: "Season 1".to_string(),
            poster_url: None,
            overview: None,
        },
    ];
    let episodes = vec![
        EpisodeRecord {
            show_id: "1399".to_string(),
            season_number: 0,
            episode_number: 1,
            name: "Special Ep".to_string(),
            air_date: Some("2011-04-01".to_string()),
            overview: None,
            still_path: None,
            runtime: None,
        },
        EpisodeRecord {
            show_id: "1399".to_string(),
            season_number: 1,
            episode_number: 1,
            name: "Winter Is Coming".to_string(),
            air_date: Some("2011-04-17".to_string()),
            overview: None,
            still_path: None,
            runtime: None,
        },
        EpisodeRecord {
            show_id: "1399".to_string(),
            season_number: 1,
            episode_number: 2,
            name: "The Kingsroad".to_string(),
            air_date: Some("2011-04-24".to_string()),
            overview: None,
            still_path: None,
            runtime: None,
        },
    ];
    src_engine
        .upsert_rich_show_detail(&detail, &seasons, &episodes)
        .await
        .unwrap();

    src_engine.add_to_watchlist("1399").await.unwrap();
    src_engine
        .set_episode_watched("1399", 0, 1, true)
        .await
        .unwrap();
    src_engine
        .set_episode_watched("1399", 1, 1, true)
        .await
        .unwrap();
    src_engine
        .update_subscriptions(&["bbc_iplayer".to_string()])
        .await
        .unwrap();

    let exported = src_engine.export_user_backup().await.unwrap();
    assert_eq!(exported.schema_version, USER_BACKUP_SCHEMA_VERSION);
    assert_eq!(exported.watchlist.len(), 1);
    assert_eq!(exported.watchlist[0].show_id, "1399");
    assert_eq!(exported.watchlist[0].title, "Game of Thrones");
    // Season 0 special included alongside regular seasons
    assert_eq!(exported.watched_episodes.len(), 2);
    assert_eq!(exported.watched_episodes[0].season_number, 0);
    assert_eq!(exported.watched_episodes[0].episode_number, 1);
    assert_eq!(exported.watched_episodes[1].season_number, 1);
    assert_eq!(exported.watched_episodes[1].episode_number, 1);
    assert!(exported
        .subscriptions
        .iter()
        .any(|s| s.provider_id == "bbc_iplayer" && s.is_enabled));

    // Restore onto a brand-new blank engine with an extra unknown provider & un-watchlisted watched show
    let mut payload_for_blank = exported.clone();
    payload_for_blank
        .subscriptions
        .push(BackupSubscriptionEntry {
            provider_id: "custom_dynamic_provider".to_string(),
            is_enabled: true,
            name: Some("Custom Stream".to_string()),
            provider_type: Some("dynamic".to_string()),
            icon_slug: None,
        });
    payload_for_blank
        .watched_episodes
        .push(BackupWatchedEpisode {
            show_id: "77777".to_string(),
            season_number: 2,
            episode_number: 3,
            watched_at: None,
        });

    let blank_engine = SqliteEngine::new(dir.path().join("blank.db"));
    blank_engine.initialize().await.unwrap();

    // Unsupported schema version rejected cleanly
    let mut bad_payload = payload_for_blank.clone();
    bad_payload.schema_version = 999;
    assert!(blank_engine.import_user_backup(&bad_payload).await.is_err());

    let summary = blank_engine
        .import_user_backup(&payload_for_blank)
        .await
        .unwrap();
    assert_eq!(summary.restored_watchlist_shows, 1);
    assert_eq!(summary.restored_watched_episodes, 3);
    assert_eq!(summary.queued_hydration_shows, 1);

    let blank_pool = blank_engine.pool().await.unwrap();
    let queued_prio: (i32,) = sqlx::query_as(
        "SELECT priority FROM tmdb_jobs WHERE job_type = 'show' AND show_id = '1399' AND season_number = -1",
    )
    .fetch_one(&blank_pool)
    .await
    .unwrap();
    assert_eq!(queued_prio.0, 100);

    assert!(blank_engine.is_in_watchlist("1399").await.unwrap());
    assert!(blank_engine
        .is_provider_enabled("custom_dynamic_provider")
        .await
        .unwrap());
    let blank_watchlist = blank_engine.get_watchlist().await.unwrap();
    assert_eq!(blank_watchlist[0].title, "Game of Thrones");

    let restored_special_season: (String,) =
        sqlx::query_as("SELECT name FROM seasons WHERE show_id = '1399' AND season_number = 0")
            .fetch_one(&blank_pool)
            .await
            .unwrap();
    assert_eq!(restored_special_season.0, "Specials");

    let restored_special_watched: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM user_watch_history WHERE show_id = '1399' AND season_number = 0 AND episode_number = 1",
    )
    .fetch_one(&blank_pool)
    .await
    .unwrap();
    assert_eq!(restored_special_watched.0, 1);
}

#[tokio::test]
async fn tier2_vacuum_into_snapshot_and_hot_swap_restore_during_concurrent_wal_writes() {
    let dir = TempDir::new().unwrap();
    let src = Arc::new(SqliteEngine::new(dir.path().join("primary.db")));
    src.initialize().await.unwrap();

    src.upsert_shows(&[
        ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: Some("British espionage drama.".to_string()),
            poster_url: Some("/sh.jpg".to_string()),
            provider_ids: vec!["apple_tv_plus".to_string()],
            popularity: Some(98.0),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "other-show".to_string(),
            title: "Other Show".to_string(),
            release_year: Some(2020),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(10.0),
            imdb_id: None,
            tvdb_id: None,
        },
    ])
    .await
    .unwrap();

    src.upsert_rich_show_detail(
        &RichShowDetail {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            tagline: Some("Misfit spies saving Britain.".to_string()),
            backdrop_url: Some("/sh-bg.jpg".to_string()),
            status: Some("Returning Series".to_string()),
            is_hydrated: true,
            ..Default::default()
        },
        &[SeasonSummary {
            season_number: 1,
            episode_count: 1,
            name: "Season 1".to_string(),
            poster_url: None,
            overview: None,
        }],
        &[EpisodeRecord {
            show_id: "slow-horses".to_string(),
            season_number: 1,
            episode_number: 1,
            name: "Failure's Contagious".to_string(),
            air_date: Some("2022-04-01".to_string()),
            overview: None,
            still_path: None,
            runtime: Some(50),
        }],
    )
    .await
    .unwrap();

    src.add_to_watchlist("slow-horses").await.unwrap();
    src.set_episode_watched("slow-horses", 1, 1, true)
        .await
        .unwrap();

    // Simulate concurrent WAL writes while taking VACUUM INTO snapshot
    let writer_src = src.clone();
    let writer = tokio::spawn(async move {
        for i in 0..10 {
            let show = ShowSearchResult {
                id: format!("concurrent-{i}"),
                title: format!("Concurrent Show {i}"),
                release_year: Some(2024),
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: Some(1.0),
                imdb_id: None,
                tvdb_id: None,
            };
            writer_src.upsert_shows(&[show]).await.unwrap();
        }
    });

    let artifact = src.export_full_database_snapshot().await.unwrap();
    writer.await.unwrap();

    assert!(artifact.raw_db_bytes > 0);
    assert!(artifact.compressed_bytes > 0);
    assert!(artifact.gzip_path.exists());

    // Restore onto a second engine that previously held a different show
    let dst = SqliteEngine::new(dir.path().join("target.db"));
    dst.initialize().await.unwrap();
    dst.upsert_shows(&[ShowSearchResult {
        id: "stale-only".to_string(),
        title: "Stale Before Restore".to_string(),
        release_year: Some(2000),
        overview: None,
        poster_url: None,
        provider_ids: vec![],
        popularity: Some(1.0),
        imdb_id: None,
        tvdb_id: None,
    }])
    .await
    .unwrap();

    let restored_bytes = dst
        .replace_database_from_gzip(&artifact.gzip_path)
        .await
        .unwrap();
    assert_eq!(restored_bytes, artifact.raw_db_bytes);

    let dst_pool = dst.pool().await.unwrap();
    let integrity: (String,) = sqlx::query_as("PRAGMA integrity_check")
        .fetch_one(&dst_pool)
        .await
        .unwrap();
    assert_eq!(integrity.0, "ok");

    assert!(dst.get_show_by_id("stale-only").await.unwrap().is_none());
    let detail = dst.get_show_detail("slow-horses").await.unwrap().unwrap();
    assert_eq!(
        detail.tagline.as_deref(),
        Some("Misfit spies saving Britain.")
    );
    assert!(dst.is_in_watchlist("slow-horses").await.unwrap());
    let fts_hits = dst.search_shows("Slow Horses").await.unwrap();
    assert!(!fts_hits.is_empty());

    let snap_dir = artifact.temp_dir().to_path_buf();
    drop(artifact);
    assert!(!snap_dir.exists());
}

#[tokio::test]
async fn tier2_corrupt_snapshot_rejects_cleanly_without_harming_live_database() {
    let dir = TempDir::new().unwrap();
    let engine = SqliteEngine::new(dir.path().join("live.db"));
    engine.initialize().await.unwrap();

    engine
        .upsert_shows(&[ShowSearchResult {
            id: "intact-1".to_string(),
            title: "Intact Show".to_string(),
            release_year: Some(2025),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(50.0),
            imdb_id: None,
            tvdb_id: None,
        }])
        .await
        .unwrap();

    // 1. Corrupt non-gzip bytes
    let bad_gz = dir.path().join("not_gzip.db.gz");
    tokio::fs::write(&bad_gz, b"definitely not gzip bytes")
        .await
        .unwrap();
    assert!(engine.replace_database_from_gzip(&bad_gz).await.is_err());

    // 2. Valid gzip wrapping garbage bytes instead of a valid SQLite DB
    let bad_sqlite_gz = dir.path().join("fake_sqlite.db.gz");
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&[0x55u8; 512]).unwrap();
    let compressed = encoder.finish().unwrap();
    tokio::fs::write(&bad_sqlite_gz, compressed).await.unwrap();
    assert!(engine
        .replace_database_from_gzip(&bad_sqlite_gz)
        .await
        .is_err());

    // Live DB and pool remain untouched and fully functional
    assert_eq!(
        engine
            .get_show_by_id("intact-1")
            .await
            .unwrap()
            .unwrap()
            .title,
        "Intact Show"
    );
    assert!(engine.pool().await.is_some());

    // Also verify no leftover staging restore files in dir
    let mut entries = tokio::fs::read_dir(dir.path()).await.unwrap();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        let name = entry.file_name().to_string_lossy().to_string();
        assert!(
            !name.starts_with(".tellywatch-restore-"),
            "Staging file leaked: {name}"
        );
    }
}
