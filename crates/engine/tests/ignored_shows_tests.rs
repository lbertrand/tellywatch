use std::sync::Arc;

use engine::{
    pure::xmltv::XmltvProgramme,
    sqlite::SqliteMigrator,
    traits::{
        DashboardStore, EpgStore, IgnoredShowStore, ScheduleStore, StorageEngine,
        StreamingAvailabilityStore, SubscriptionStore, UserBackupStore,
    },
    SqliteEngine, StreamingAvailabilityParser,
};
use shared::models::ScheduleItem;
use tempfile::TempDir;

async fn setup_engine() -> (TempDir, Arc<SqliteEngine>) {
    let dir = TempDir::new().expect("temp dir");
    let db_path = dir.path().join("test.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.expect("initialize engine");
    (dir, engine)
}

async fn seed_provider(engine: &SqliteEngine, id: &str, name: &str, provider_type: &str) {
    let pool = engine.pool().await.unwrap();
    sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES (?, ?, ?)")
        .bind(id)
        .bind(name)
        .bind(provider_type)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT OR IGNORE INTO provider_regions (provider_id, region) VALUES (?, 'GB')")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn migration_0044_exists_and_ignored_shows_filter_home_schedule_and_roundtrip_backup() {
    assert!(SqliteMigrator::has_migration(44));
    let (_dir, engine) = setup_engine().await;

    seed_provider(&engine, "bbc_iplayer", "BBC iPlayer", "free_to_air").await;
    seed_provider(&engine, "itvx", "ITVX", "free_to_air").await;
    engine
        .update_subscriptions(&["bbc_iplayer".into(), "itvx".into()])
        .await
        .unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT INTO shows (id, title, original_title, release_year, origin_country, original_network, provider_ids, popularity) \
         VALUES \
         ('101', 'EastEnders', 'EastEnders', 1985, 'GB', 'BBC One', '[\"bbc_iplayer\"]', 95.0), \
         ('202', 'Unforgotten', 'Unforgotten', 2015, 'GB', 'ITV1', '[\"itvx\"]', 80.0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO seasons (show_id, season_number, name, episode_count) VALUES ('101', 1, 'S1', 10), ('202', 7, 'S7', 6)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episodes (show_id, season_number, episode_number, name, air_date) VALUES \
         ('101', 1, 1, 'Episode 1', '2026-12-28'), \
         ('202', 7, 1, 'Episode 1', '2027-01-03')",
    )
    .execute(&pool)
    .await
    .unwrap();

    // TVMaze schedule items (EastEnders matched by show_id, plus an unmatched daytime show by title only)
    engine
        .insert_schedule_items(&[
            ScheduleItem {
                id: "tvmaze_ee".into(),
                show_title: "EastEnders".into(),
                episode_title: "Episode 1".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2026-12-28".into(),
                air_time: "19:30".into(),
                provider_id: "bbc_iplayer".into(),
                provider_name: "BBC iPlayer".into(),
                is_free_to_air: true,
                deep_link: None,
                poster_url: None,
                description: None,
                network_name: Some("BBC One".into()),
                show_id: Some("101".into()),
            },
            ScheduleItem {
                id: "tvmaze_daytime".into(),
                show_title: "Daytime Quiz".into(),
                episode_title: "Episode 40".into(),
                season_number: 1,
                episode_number: 40,
                air_date: "2026-12-29".into(),
                air_time: "15:00".into(),
                provider_id: "itvx".into(),
                provider_name: "ITVX".into(),
                is_free_to_air: true,
                deep_link: None,
                poster_url: None,
                description: None,
                network_name: Some("ITV1".into()),
                show_id: None,
            },
            ScheduleItem {
                id: "tvmaze_unf".into(),
                show_title: "Unforgotten".into(),
                episode_title: "Episode 1".into(),
                season_number: 7,
                episode_number: 1,
                air_date: "2027-01-03".into(),
                air_time: "21:00".into(),
                provider_id: "itvx".into(),
                provider_name: "ITVX".into(),
                is_free_to_air: true,
                deep_link: None,
                poster_url: None,
                description: None,
                network_name: Some("ITV1".into()),
                show_id: Some("202".into()),
            },
        ])
        .await
        .unwrap();

    // Streaming Availability drop for EastEnders
    let motn_json = r#"{
        "changes": [{
            "changeType": "upcoming",
            "itemType": "episode",
            "showId": "ee",
            "showType": "series",
            "season": 1,
            "episode": 1,
            "service": { "id": "iplayer", "name": "BBC iPlayer" },
            "streamingOptionType": "free",
            "timestamp": 1798486200
        }],
        "shows": {
            "ee": { "id": "ee", "tmdbId": "tv/101", "title": "EastEnders", "firstAirYear": 1985 }
        },
        "hasMore": false
    }"#;
    let motn_page = StreamingAvailabilityParser::parse_changes_page(motn_json).unwrap();
    engine
        .replace_streaming_upcoming_drops("GB", &motn_page.drops, "2026-12-27T12:00:00Z")
        .await
        .unwrap();

    // EPG programme for Daytime Quiz (title-only)
    engine
        .replace_epg_programmes(
            "https://example.com/epg.xml",
            &[XmltvProgramme {
                id: "epg:itv1:daytime".into(),
                channel_id: "ITV1.uk".into(),
                channel_name: "ITV1".into(),
                provider_id: "itvx".into(),
                title: "Daytime Quiz".into(),
                normalized_title: "daytime quiz".into(),
                sub_title: None,
                season_number: Some(1),
                episode_number: Some(40),
                start_utc: "2026-12-29T15:00:00Z".into(),
                stop_utc: "2026-12-29T16:00:00Z".into(),
                uk_air_date: "2026-12-29".into(),
                uk_air_time: "15:00".into(),
                description: None,
            }],
            "2026-12-27T12:00:00Z",
        )
        .await
        .unwrap();

    // Ignore EastEnders (by show_id) and Daytime Quiz (title-only, case/whitespace variant)
    let ee_entry = engine
        .add_ignored_show(Some("101"), "EastEnders", None)
        .await
        .unwrap();
    let dq_entry = engine
        .add_ignored_show(None, "  daytime   quiz ", None)
        .await
        .unwrap();
    assert_eq!(dq_entry.normalized_title, "daytime quiz");
    assert_eq!(engine.get_ignored_shows().await.unwrap().len(), 2);

    // Home Upcoming Drops, Premieres, and Trending exclude ignored shows
    let drops = engine.get_upcoming_drops_from("2026-12-27").await.unwrap();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].show_title, "Unforgotten");

    let premieres = engine
        .get_upcoming_premieres_from("2026-12-27")
        .await
        .unwrap();
    assert!(premieres.is_empty());

    let trending = engine.get_trending_shows().await.unwrap();
    assert_eq!(trending.len(), 1);
    assert_eq!(trending[0].title, "Unforgotten");

    // Schedule & EPG exclude ignored shows
    let sched = engine.get_filtered_schedule().await.unwrap();
    assert_eq!(sched.len(), 1);
    assert_eq!(sched[0].show_title, "Unforgotten");
    assert!(engine.get_epg_schedule_items().await.unwrap().is_empty());

    // Tier 1 Backup exports and restores ignored_shows cleanly
    let backup = engine.export_user_backup().await.unwrap();
    assert_eq!(backup.ignored_shows.len(), 2);

    assert!(engine.remove_ignored_show(ee_entry.id).await.unwrap());
    assert_eq!(
        engine
            .remove_ignored_show_by_key(None, Some("Daytime Quiz"))
            .await
            .unwrap(),
        1
    );
    assert!(engine.get_ignored_shows().await.unwrap().is_empty());

    // Un-ignoring restores EastEnders & Daytime Quiz immediately
    let drops_restored_view = engine.get_upcoming_drops_from("2026-12-27").await.unwrap();
    assert!(drops_restored_view
        .iter()
        .any(|d| d.show_title == "EastEnders"));

    // Restoring backup brings ignored_shows back
    let summary = engine.import_user_backup(&backup).await.unwrap();
    assert_eq!(summary.restored_ignored_shows, 2);
    assert_eq!(engine.get_ignored_shows().await.unwrap().len(), 2);
}
