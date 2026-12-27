use std::collections::HashSet;
use std::sync::Arc;

use axum::{
    extract::Query,
    http::{HeaderMap, StatusCode},
    routing::get,
    Router,
};
use engine::{
    pure::xmltv::XmltvProgramme,
    sqlite::SqliteMigrator,
    traits::{
        DashboardStore, EpgStore, ScheduleStore, ShowAvailabilityStore, StorageEngine,
        StreamingAvailabilityStore, SubscriptionStore, WatchlistStore,
    },
    DropDeduplicator, SqliteEngine, StreamingAvailabilityClient, StreamingAvailabilityParser,
    XmltvEpgClient,
};
use shared::models::{DateSource, RawScheduleDrop, RegionalDate, ScheduleItem};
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

#[allow(clippy::too_many_arguments)]
async fn seed_show(
    engine: &SqliteEngine,
    id: &str,
    title: &str,
    imdb_id: Option<&str>,
    release_year: i64,
    origin_country: &str,
    original_network: &str,
    provider_ids: &str,
) {
    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT INTO shows (id, title, original_title, imdb_id, release_year, origin_country, original_network, provider_ids, popularity) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 50.0)",
    )
    .bind(id)
    .bind(title)
    .bind(title)
    .bind(imdb_id)
    .bind(release_year)
    .bind(origin_country)
    .bind(original_network)
    .bind(provider_ids)
    .execute(&pool)
    .await
    .unwrap();
}

async fn seed_episode(
    engine: &SqliteEngine,
    show_id: &str,
    season: i64,
    episode: i64,
    name: &str,
    air_date: Option<&str>,
) {
    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT OR IGNORE INTO seasons (show_id, season_number, name, episode_count) VALUES (?, ?, ?, 10)",
    )
    .bind(show_id)
    .bind(season)
    .bind(format!("Season {season}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episodes (show_id, season_number, episode_number, name, air_date) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(show_id)
    .bind(season)
    .bind(episode)
    .bind(name)
    .bind(air_date)
    .execute(&pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn migration_0043_exists_and_creates_streaming_availability_metadata_table() {
    assert!(SqliteMigrator::has_migration(43));
    let (_dir, engine) = setup_engine().await;
    assert_eq!(
        engine
            .get_streaming_availability_sync_metadata()
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn streaming_availability_links_by_tmdb_and_imdb_id_and_surfaces_drops_and_availability() {
    let (_dir, engine) = setup_engine().await;
    seed_provider(&engine, "sky_tv", "Sky TV", "subscription").await;
    seed_provider(&engine, "now_tv", "NOW", "subscription").await;
    seed_provider(&engine, "disney_plus_uk", "Disney+ UK", "subscription").await;

    engine
        .update_subscriptions(&[
            "bbc_iplayer".into(),
            "itvx".into(),
            "channel4".into(),
            "sky_tv".into(),
            "now_tv".into(),
            "disney_plus_uk".into(),
        ])
        .await
        .unwrap();

    // High Potential (US / ABC, empty provider_ids)
    seed_show(
        &engine,
        "226637",
        "High Potential",
        Some("tt22091076"),
        2024,
        "US",
        "ABC",
        r#"[]"#,
    )
    .await;
    seed_episode(&engine, "226637", 3, 1, "Garage Band", Some("2027-01-05")).await;

    // Baywatch homonyms: 1989 vs 2027 reboot (exact TMDB ID avoids homonym confusion!)
    seed_show(
        &engine,
        "4386",
        "Baywatch",
        Some("tt0096542"),
        1989,
        "US",
        "NBC",
        r#"["itvx"]"#,
    )
    .await;
    seed_episode(
        &engine,
        "4386",
        1,
        1,
        "Panic at Malibu Pier",
        Some("1989-04-23"),
    )
    .await;
    seed_show(
        &engine,
        "248172",
        "Baywatch",
        Some("tt99999999"),
        2027,
        "US",
        "FOX",
        r#"[]"#,
    )
    .await;
    seed_episode(&engine, "248172", 1, 1, "New Watch", Some("2027-01-06")).await;

    // DIG (US / Peacock) - matched by IMDb ID fallback when tmdbId omitted
    seed_show(
        &engine,
        "290826",
        "DIG",
        Some("tt30000001"),
        2026,
        "US",
        "Peacock",
        r#"[]"#,
    )
    .await;
    seed_episode(&engine, "290826", 1, 1, "Episode 1", Some("2026-11-23")).await;

    // Unforgotten (GB / ITV1) - also in TVMaze schedule_items
    seed_show(
        &engine,
        "62505",
        "Unforgotten",
        Some("tt4192812"),
        2015,
        "GB",
        "ITV1",
        r#"["itvx"]"#,
    )
    .await;
    seed_episode(&engine, "62505", 7, 1, "Episode 1", Some("2027-01-03")).await;

    // Old back-catalogue boxset (Peep Show 2003) -> must be stored in streaming_upcoming_drops
    // but filtered out of Home Upcoming Drops / Premieres.
    seed_show(
        &engine,
        "815",
        "Peep Show",
        Some("tt0387764"),
        2003,
        "GB",
        "Channel 4",
        r#"["now_tv"]"#,
    )
    .await;
    seed_episode(&engine, "815", 1, 1, "Warring Factions", Some("2003-09-19")).await;

    engine.add_to_watchlist("226637").await.unwrap();
    engine.add_to_watchlist("290826").await.unwrap();

    // Primary TVMaze entry for Unforgotten
    engine
        .insert_schedule_items(&[ScheduleItem {
            id: "tvmaze_3856474".into(),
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
            network_name: Some("ITVX".into()),
            show_id: Some("62505".into()),
        }])
        .await
        .unwrap();

    let json = r#"{
        "changes": [
            {
                "changeType": "upcoming",
                "itemType": "season",
                "showId": "hp",
                "showType": "series",
                "season": 3,
                "service": { "id": "disney", "name": "Disney+" },
                "streamingOptionType": "subscription",
                "timestamp": 1799236800,
                "link": "https://www.disneyplus.com/series/high-potential"
            },
            {
                "changeType": "upcoming",
                "itemType": "episode",
                "showId": "dig",
                "showType": "series",
                "season": 1,
                "episode": 1,
                "service": { "id": "now", "name": "NOW" },
                "streamingOptionType": "sub",
                "timestamp": 1798977600
            },
            {
                "changeType": "upcoming",
                "itemType": "show",
                "showId": "bw",
                "showType": "series",
                "service": { "id": "now", "name": "NOW" },
                "streamingOptionType": "sub",
                "timestamp": 1799582400
            },
            {
                "changeType": "upcoming",
                "itemType": "season",
                "showId": "unf",
                "showType": "series",
                "season": 7,
                "service": { "id": "itvx", "name": "ITVX" },
                "streamingOptionType": "free",
                "timestamp": 1798977600
            },
            {
                "changeType": "upcoming",
                "itemType": "episode",
                "showId": "peep",
                "showType": "series",
                "season": 1,
                "episode": 1,
                "service": { "id": "now", "name": "Now" },
                "streamingOptionType": "addon",
                "timestamp": 1798416000
            }
        ],
        "shows": {
            "hp": { "id": "hp", "tmdbId": "tv/226637", "imdbId": "tt22091076", "title": "High Potential", "firstAirYear": 2024 },
            "dig": { "id": "dig", "imdbId": "tt30000001", "title": "DIG", "firstAirYear": 2026 },
            "bw": { "id": "bw", "tmdbId": "tv/248172", "title": "Baywatch", "firstAirYear": 2027 },
            "unf": { "id": "unf", "tmdbId": "tv/62505", "title": "Unforgotten", "firstAirYear": 2015 },
            "peep": { "id": "peep", "tmdbId": "tv/815", "title": "Peep Show", "firstAirYear": 2003 }
        },
        "hasMore": false
    }"#;

    let page = StreamingAvailabilityParser::parse_changes_page(json).unwrap();
    let inserted = engine
        .replace_streaming_upcoming_drops("GB", &page.drops, "2026-12-27T12:00:00Z")
        .await
        .unwrap();
    assert_eq!(inserted, 5);

    // schedule_items must remain strictly untouched by streaming_upcoming_drops writes
    let pool = engine.pool().await.unwrap();
    let sched_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM schedule_items")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sched_count, 1);

    let drops = engine.get_upcoming_drops_from("2026-12-27").await.unwrap();
    let titles: Vec<&str> = drops.iter().map(|d| d.show_title.as_str()).collect();
    assert!(titles.contains(&"High Potential"), "got {titles:?}");
    assert!(titles.contains(&"DIG"), "got {titles:?}");
    assert!(titles.contains(&"Baywatch"), "got {titles:?}");
    assert!(titles.contains(&"Unforgotten"), "got {titles:?}");
    assert!(
        !titles.contains(&"Peep Show"),
        "back-catalogue boxset should be filtered from Home drops"
    );

    // High Potential gets its real episode name "Garage Band" and watchlist priority
    let hp = drops
        .iter()
        .find(|d| d.show_title == "High Potential")
        .unwrap();
    assert_eq!(hp.air_date, "2027-01-06");
    assert_eq!(hp.season_number, 3);
    assert_eq!(hp.episode_number, 1);
    assert_eq!(hp.episode_title, "Garage Band");
    assert!(hp.in_watchlist);

    // Baywatch links to 2027 reboot (248172), not 1989 (4386)
    let bw = drops.iter().find(|d| d.show_title == "Baywatch").unwrap();
    assert_eq!(bw.show_id.as_deref(), Some("248172"));

    // Unforgotten is not double-counted across TVMaze + MotN
    let unf = drops
        .iter()
        .find(|d| d.show_title == "Unforgotten")
        .unwrap();
    assert_eq!(unf.total_episodes_in_window, 1);

    // Schedule deduplicates Unforgotten (preferring TVMaze over motn:%)
    let sched = engine.get_filtered_schedule().await.unwrap();
    let unf_sched: Vec<_> = sched
        .iter()
        .filter(|s| s.show_title == "Unforgotten")
        .collect();
    assert_eq!(unf_sched.len(), 1);
    assert_eq!(unf_sched[0].id, "tvmaze_3856474");

    // Premieres (30d) includes DIG S1E1 & Baywatch S1E1
    let premieres = engine
        .get_upcoming_premieres_from("2026-12-27")
        .await
        .unwrap();
    assert!(premieres.iter().any(|p| p.show_title == "DIG"));
    assert!(premieres.iter().any(|p| p.show_title == "Baywatch"));

    // Availability for High Potential resolves S3E1 to UK-verified 2027-01-06
    let avail = engine.get_show_availability("226637").await.unwrap();
    assert!(matches!(
        avail.regional_date_for(3, 1),
        Some(RegionalDate::Confirmed {
            date,
            source: DateSource::UkSchedule,
            ..
        }) if date == "2027-01-06"
    ));

    // Clear removes streaming_upcoming_drops & metadata, keeping TVMaze schedule_items intact
    let cleared = engine.clear_streaming_upcoming_drops().await.unwrap();
    assert_eq!(cleared, 5);
    assert_eq!(
        engine
            .get_streaming_availability_sync_metadata()
            .await
            .unwrap(),
        None
    );
    let sched_after = engine.get_filtered_schedule().await.unwrap();
    assert_eq!(sched_after.len(), 1);
    assert_eq!(sched_after[0].id, "tvmaze_3856474");
}

#[tokio::test]
async fn abc_disney_plus_candidate_and_verified_epg_appear_in_dashboard_while_reruns_excluded() {
    let (_dir, engine) = setup_engine().await;
    seed_provider(&engine, "sky_tv", "Sky TV", "subscription").await;
    seed_provider(&engine, "disney_plus_uk", "Disney+ UK", "subscription").await;
    engine
        .update_subscriptions(&[
            "bbc_iplayer".into(),
            "sky_tv".into(),
            "disney_plus_uk".into(),
        ])
        .await
        .unwrap();

    seed_show(
        &engine,
        "260471",
        "Shifting Gears",
        None,
        2025,
        "US",
        "ABC",
        r#"["disney_plus_uk"]"#,
    )
    .await;
    seed_episode(&engine, "260471", 3, 1, "Episode 1", Some("2027-01-06")).await;

    seed_show(
        &engine,
        "999001",
        "Sky Imported Show",
        None,
        2025,
        "US",
        "Peacock",
        r#"["sky_tv"]"#,
    )
    .await;
    seed_episode(&engine, "999001", 2, 4, "Fresh Episode", Some("2026-12-20")).await;

    seed_show(
        &engine,
        "999002",
        "Old Syndication Rerun",
        None,
        2010,
        "US",
        "NBC",
        r#"["sky_tv"]"#,
    )
    .await;
    seed_episode(&engine, "999002", 1, 1, "Pilot", Some("2010-09-20")).await;

    engine
        .replace_epg_programmes(
            "https://example.com/epg.xml.gz",
            &[
                XmltvProgramme {
                    id: "epg:sky1:2026-12-28T21:00:00Z:sky imported show".into(),
                    channel_id: "SkyOne.uk".into(),
                    channel_name: "Sky One".into(),
                    provider_id: "sky_tv".into(),
                    title: "Sky Imported Show".into(),
                    normalized_title: "sky imported show".into(),
                    sub_title: None,
                    season_number: Some(2),
                    episode_number: Some(4),
                    start_utc: "2026-12-28T21:00:00Z".into(),
                    stop_utc: "2026-12-28T22:00:00Z".into(),
                    uk_air_date: "2026-12-28".into(),
                    uk_air_time: "21:00".into(),
                    description: None,
                },
                XmltvProgramme {
                    id: "epg:sky1:2026-12-28T07:00:00Z:repeat".into(),
                    channel_id: "UandAlibi.uk".into(),
                    channel_name: "U&Alibi".into(),
                    provider_id: "sky_tv".into(),
                    title: "Sky Imported Show".into(),
                    normalized_title: "sky imported show".into(),
                    sub_title: None,
                    season_number: None,
                    episode_number: None,
                    start_utc: "2026-12-28T07:00:00Z".into(),
                    stop_utc: "2026-12-28T08:00:00Z".into(),
                    uk_air_date: "2026-12-28".into(),
                    uk_air_time: "07:00".into(),
                    description: None,
                },
                XmltvProgramme {
                    id: "epg:sky1:2026-12-28T10:00:00Z:old".into(),
                    channel_id: "SkyOne.uk".into(),
                    channel_name: "Sky One".into(),
                    provider_id: "sky_tv".into(),
                    title: "Old Syndication Rerun".into(),
                    normalized_title: "old syndication rerun".into(),
                    sub_title: None,
                    season_number: Some(1),
                    episode_number: Some(1),
                    start_utc: "2026-12-28T10:00:00Z".into(),
                    stop_utc: "2026-12-28T11:00:00Z".into(),
                    uk_air_date: "2026-12-28".into(),
                    uk_air_time: "10:00".into(),
                    description: None,
                },
            ],
            "2026-12-27T12:00:00Z",
        )
        .await
        .unwrap();

    let drops = engine.get_upcoming_drops_from("2026-12-27").await.unwrap();
    let titles: Vec<&str> = drops.iter().map(|d| d.show_title.as_str()).collect();
    assert!(titles.contains(&"Shifting Gears"), "got {titles:?}");
    assert!(titles.contains(&"Sky Imported Show"), "got {titles:?}");
    assert!(!titles.contains(&"Old Syndication Rerun"), "got {titles:?}");
}

#[tokio::test]
async fn multi_feed_epg_sync_isolates_failing_feed_and_deduplicates_programmes() {
    let (_dir, engine) = setup_engine().await;
    let xml_feed_a = r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="BBC1.uk"><display-name>BBC One</display-name></channel>
  <programme start="20270104210000 +0000" stop="20270104220000 +0000" channel="BBC1.uk">
    <title>Silent Witness</title>
    <episode-num system="xmltv_ns">29.0.</episode-num>
  </programme>
</tv>"#;
    let xml_feed_b = r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="BBC1.uk"><display-name>BBC One</display-name></channel>
  <programme start="20270104210000 +0000" stop="20270104220000 +0000" channel="BBC1.uk">
    <title>Silent Witness</title>
    <desc>Longer description from 7-day feed</desc>
  </programme>
  <programme start="20270105210000 +0000" stop="20270105220000 +0000" channel="BBC1.uk">
    <title>Waterloo Road</title>
  </programme>
</tv>"#;

    let app = Router::new()
        .route(
            "/feed_a.xml",
            get(move || async move { (StatusCode::OK, xml_feed_a) }),
        )
        .route(
            "/feed_b.xml",
            get(move || async move { (StatusCode::OK, xml_feed_b) }),
        )
        .route(
            "/feed_broken.xml",
            get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "upstream error") }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = XmltvEpgClient::new();
    let urls = vec![
        format!("http://{addr}/feed_broken.xml"),
        format!("http://{addr}/feed_a.xml"),
        format!("http://{addr}/feed_b.xml"),
    ];

    // Broken feed should be isolated; feed_a + feed_b deduplicate Silent Witness (keeping numbered S30E01) + add Waterloo Road
    let count = client.sync_epg_feeds(&urls, &*engine, true).await.unwrap();
    assert_eq!(count, 2);

    let active = engine
        .get_active_epg_programmes("2027-01-01")
        .await
        .unwrap();
    assert_eq!(active.len(), 2);
    let sw = active.iter().find(|p| p.title == "Silent Witness").unwrap();
    assert_eq!(sw.season_number, Some(30));
    assert_eq!(sw.episode_number, Some(1));

    // If all feeds fail, existing cache is preserved intact
    let all_fail = client
        .sync_epg_feeds(&[format!("http://{addr}/feed_broken.xml")], &*engine, true)
        .await;
    assert!(all_fail.is_err());
    assert_eq!(
        engine
            .get_epg_sync_metadata()
            .await
            .unwrap()
            .unwrap()
            .programme_count,
        2
    );

    handle.abort();
}

#[tokio::test]
async fn streaming_availability_client_supports_direct_rapidapi_pagination_cooldown_and_empty_preservation(
) {
    let (_dir, engine) = setup_engine().await;
    let return_empty = Arc::new(tokio::sync::RwLock::new(false));
    let empty_flag = return_empty.clone();

    let app = Router::new().route(
        "/changes",
        get(move |headers: HeaderMap, Query(params): Query<Vec<(String, String)>>| {
            let empty_flag = empty_flag.clone();
            async move {
                let has_direct = headers
                    .get("X-API-Key")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v == "test-secret");
                let has_rapid = headers
                    .get("X-RapidAPI-Key")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v == "test-secret");
                if !has_direct && !has_rapid {
                    return (StatusCode::UNAUTHORIZED, "unauthorized".to_string());
                }
                if *empty_flag.read().await {
                    return (
                        StatusCode::OK,
                        r#"{"changes":[],"shows":{},"hasMore":false}"#.to_string(),
                    );
                }

                let item_type = params
                    .iter()
                    .find(|(k, _)| k == "item_type")
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                let cursor = params
                    .iter()
                    .find(|(k, _)| k == "cursor")
                    .map(|(_, v)| v.as_str());

                let payload = match (item_type, cursor) {
                    ("season", None) => {
                        r#"{"changes":[{"changeType":"upcoming","itemType":"season","showId":"s1","showType":"series","season":3,"service":{"id":"disney","name":"Disney+"},"streamingOptionType":"sub","timestamp":1799236800}],"shows":{"s1":{"id":"s1","tmdbId":"tv/226637","title":"High Potential"}},"hasMore":true,"nextCursor":"p2"}"#
                    }
                    ("season", Some("p2")) => {
                        r#"{"changes":[{"changeType":"upcoming","itemType":"season","showId":"s2","showType":"series","season":2,"service":{"id":"netflix","name":"Netflix"},"streamingOptionType":"sub","timestamp":1799928000}],"shows":{"s2":{"id":"s2","tmdbId":"tv/108545","title":"3 Body Problem"}},"hasMore":false}"#
                    }
                    _ => r#"{"changes":[],"shows":{},"hasMore":false}"#,
                };
                (StatusCode::OK, payload.to_string())
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = StreamingAvailabilityClient::new().with_base_url(format!("http://{addr}"));
    let count = client
        .sync_upcoming_changes(
            "test-secret",
            false,
            "GB",
            &["disney", "netflix"],
            &*engine,
            false,
        )
        .await
        .unwrap();
    assert_eq!(count, 2);

    // Cooldown skips empty upstream response when !force
    *return_empty.write().await = true;
    let cached = client
        .sync_upcoming_changes(
            "test-secret",
            true,
            "GB",
            &["disney", "netflix"],
            &*engine,
            false,
        )
        .await
        .unwrap();
    assert_eq!(cached, 2);

    // Force sync with empty response returns Err and preserves existing cache
    let err = client
        .sync_upcoming_changes(
            "test-secret",
            true,
            "GB",
            &["disney", "netflix"],
            &*engine,
            true,
        )
        .await;
    assert!(err.is_err());
    assert_eq!(
        engine
            .get_streaming_availability_sync_metadata()
            .await
            .unwrap()
            .unwrap()
            .item_count,
        2
    );

    handle.abort();
}

#[test]
fn drop_deduplicator_collapses_same_episode_across_sources_without_double_counting() {
    let enabled: HashSet<String> = ["itvx".to_string()].into_iter().collect();
    let drops = vec![
        RawScheduleDrop {
            id: "motn:62505:s7:e1:itvx:2027-01-03".into(),
            show_id: Some("62505".into()),
            show_title: "Unforgotten".into(),
            episode_title: "Season 7 Premiere".into(),
            season_number: 7,
            episode_number: 1,
            air_date: "2027-01-03".into(),
            air_time: None,
            provider_id: "itvx".into(),
            provider_name: "ITVX".into(),
            network_name: Some("ITVX".into()),
            poster_url: None,
            is_free_to_air: true,
        },
        RawScheduleDrop {
            id: "tvmaze_3856474".into(),
            show_id: Some("62505".into()),
            show_title: "Unforgotten".into(),
            episode_title: "Episode 1".into(),
            season_number: 7,
            episode_number: 1,
            air_date: "2027-01-03".into(),
            air_time: Some("21:00".into()),
            provider_id: "itvx".into(),
            provider_name: "ITVX".into(),
            network_name: Some("ITV1".into()),
            poster_url: Some("https://poster.jpg".into()),
            is_free_to_air: true,
        },
    ];

    let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled, "2026-12-27");
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].total_episodes_in_window, 1);
    assert_eq!(cards[0].air_time.as_deref(), Some("21:00"));
    assert_eq!(cards[0].poster_url.as_deref(), Some("https://poster.jpg"));
}

#[tokio::test]
async fn sky_tv_only_subscriber_receives_now_tv_streaming_drops_without_back_catalogue_clutter() {
    let (_dir, engine) = setup_engine().await;
    seed_provider(&engine, "sky_tv", "Sky TV", "subscription").await;
    seed_provider(&engine, "now_tv", "NOW", "subscription").await;

    // Only sky_tv is enabled (now_tv is NOT enabled).
    engine
        .update_subscriptions(&["sky_tv".into()])
        .await
        .unwrap();

    seed_show(
        &engine,
        "290826",
        "DIG",
        Some("tt30000001"),
        2026,
        "US",
        "Peacock",
        r#"[]"#,
    )
    .await;
    seed_episode(&engine, "290826", 1, 1, "Episode 1", Some("2026-11-23")).await;

    seed_show(
        &engine,
        "815",
        "Peep Show",
        Some("tt0387764"),
        2003,
        "GB",
        "Channel 4",
        r#"["now_tv"]"#,
    )
    .await;
    seed_episode(&engine, "815", 1, 1, "Warring Factions", Some("2003-09-19")).await;

    let json = r#"{
        "changes": [
            {
                "changeType": "upcoming",
                "itemType": "episode",
                "showId": "dig",
                "showType": "series",
                "season": 1,
                "episode": 1,
                "service": { "id": "now", "name": "NOW" },
                "streamingOptionType": "subscription",
                "timestamp": 1798977600
            },
            {
                "changeType": "upcoming",
                "itemType": "episode",
                "showId": "peep",
                "showType": "series",
                "season": 1,
                "episode": 1,
                "service": { "id": "now", "name": "NOW" },
                "streamingOptionType": "subscription",
                "timestamp": 1798416000
            }
        ],
        "shows": {
            "dig": { "id": "dig", "tmdbId": "tv/290826", "imdbId": "tt30000001", "title": "DIG", "firstAirYear": 2026 },
            "peep": { "id": "peep", "tmdbId": "tv/815", "title": "Peep Show", "firstAirYear": 2003, "lastAirYear": 2015 }
        },
        "hasMore": false
    }"#;

    let page = StreamingAvailabilityParser::parse_changes_page(json).unwrap();
    engine
        .replace_streaming_upcoming_drops("GB", &page.drops, "2026-12-27T12:00:00Z")
        .await
        .unwrap();

    // 1. Home Upcoming Drops (14d) surfaces DIG mapped to sky_tv, and excludes Peep Show
    let drops = engine.get_upcoming_drops_from("2026-12-27").await.unwrap();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].show_title, "DIG");
    assert_eq!(drops[0].provider_id, "sky_tv");
    assert_eq!(drops[0].network_name.as_deref(), Some("NOW / Sky"));

    // 2. Premieres (30d) surfaces DIG mapped to sky_tv, and excludes Peep Show
    let premieres = engine
        .get_upcoming_premieres_from("2026-12-27")
        .await
        .unwrap();
    assert_eq!(premieres.len(), 1);
    assert_eq!(premieres[0].show_title, "DIG");
    assert_eq!(premieres[0].provider_id, "sky_tv");

    // 3. Schedule surfaces DIG mapped to sky_tv, and excludes Peep Show
    let sched = engine.get_filtered_schedule().await.unwrap();
    assert_eq!(sched.len(), 1);
    assert_eq!(sched[0].show_title, "DIG");
    assert_eq!(sched[0].provider_id, "sky_tv");
    assert_eq!(sched[0].network_name.as_deref(), Some("NOW / Sky"));

    // 4. Show Availability confirms UK schedule date and includes Sky TV in watch_on
    let avail = engine.get_show_availability("290826").await.unwrap();
    assert!(
        avail.watch_on.iter().any(|w| w == "Sky TV"),
        "got {:?}",
        avail.watch_on
    );
    assert!(matches!(
        avail.regional_date_for(1, 1),
        Some(RegionalDate::Confirmed {
            date,
            source: DateSource::UkSchedule,
            ..
        }) if date == "2027-01-03"
    ));
}

#[tokio::test]
async fn streaming_availability_client_splits_now_episode_pass_and_jumps_past_boxset_floods() {
    let app = Router::new().route(
        "/changes",
        get(move |Query(params): Query<Vec<(String, String)>>| async move {
            let item_type = params
                .iter()
                .find(|(k, _)| k == "item_type")
                .map(|(_, v)| v.as_str())
                .unwrap_or("");
            let catalogs = params
                .iter()
                .find(|(k, _)| k == "catalogs")
                .map(|(_, v)| v.as_str())
                .unwrap_or("");
            let cursor = params
                .iter()
                .find(|(k, _)| k == "cursor")
                .map(|(_, v)| v.as_str());
            let from = params
                .iter()
                .find(|(k, _)| k == "from")
                .map(|(_, v)| v.as_str());

            if item_type != "episode" {
                return (
                    StatusCode::OK,
                    r#"{"changes":[],"shows":{},"hasMore":false}"#.to_string(),
                );
            }

            if catalogs == "disney,netflix" {
                return (
                    StatusCode::OK,
                    r#"{"changes":[{"changeType":"upcoming","itemType":"episode","showId":"d1","showType":"series","season":2,"episode":4,"service":{"id":"disney","name":"Disney+"},"streamingOptionType":"subscription","timestamp":1799236800}],"shows":{"d1":{"id":"d1","tmdbId":"tv/100001","title":"Disney Weekly","firstAirYear":2025}},"hasMore":false}"#.to_string(),
                );
            }

            assert_eq!(catalogs, "now", "unexpected catalogs param: {catalogs}");
            assert_ne!(
                cursor,
                Some("peep-page-2"),
                "client should jump via `from` instead of paging into peep-page-2"
            );

            if from == Some("1798502400") {
                return (
                    StatusCode::OK,
                    r#"{"changes":[{"changeType":"upcoming","itemType":"episode","showId":"dig","showType":"series","season":1,"episode":1,"service":{"id":"now","name":"NOW"},"streamingOptionType":"subscription","timestamp":1798977600}],"shows":{"dig":{"id":"dig","tmdbId":"tv/290826","title":"DIG","firstAirYear":2026}},"hasMore":false}"#.to_string(),
                );
            }

            assert!(
                from.is_none(),
                "expected jump to next UTC midnight 1798502400, got from={from:?}"
            );

            // First NOW episode page: 15 episodes of 2003-2015 Peep Show split across two timestamps on 2026-12-28
            let changes: Vec<String> = (1..=15)
                .map(|ep| {
                    let ts = if ep <= 8 { 1798416000 } else { 1798419600 };
                    format!(
                        r#"{{"changeType":"upcoming","itemType":"episode","showId":"peep","showType":"series","season":1,"episode":{ep},"service":{{"id":"now","name":"NOW"}},"streamingOptionType":"subscription","timestamp":{ts}}}"#
                    )
                })
                .collect();
            let payload = format!(
                r#"{{"changes":[{}],"shows":{{"peep":{{"id":"peep","tmdbId":"tv/815","title":"Peep Show","firstAirYear":2003,"lastAirYear":2015}}}},"hasMore":true,"nextCursor":"peep-page-2"}}"#,
                changes.join(",")
            );
            (StatusCode::OK, payload)
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = StreamingAvailabilityClient::new().with_base_url(format!("http://{addr}"));
    let drops = client
        .fetch_upcoming_changes("test-key", false, "GB", &["disney", "netflix", "now"])
        .await
        .unwrap();

    assert!(
        drops.iter().any(|d| d.show_title == "Disney Weekly"),
        "missing Disney Weekly in {drops:?}"
    );
    assert!(
        drops
            .iter()
            .any(|d| d.show_title == "DIG" && d.air_date == "2027-01-03"),
        "missing jumped NOW episode DIG in {drops:?}"
    );

    handle.abort();
}

#[tokio::test]
async fn watchlist_back_catalogue_boxset_surfaces_unwatched_episodes_and_hides_watched_ones() {
    let (_dir, engine) = setup_engine().await;
    seed_provider(&engine, "sky_tv", "Sky TV", "subscription").await;
    seed_provider(&engine, "now_tv", "NOW", "subscription").await;
    seed_provider(&engine, "itvx", "ITVX", "free_to_air").await;

    engine
        .update_subscriptions(&["sky_tv".into(), "itvx".into()])
        .await
        .unwrap();

    // Watchlist back-catalogue show (Stargate Atlantis, 2004)
    seed_show(
        &engine,
        "2290",
        "Stargate Atlantis",
        Some("tt0374455"),
        2004,
        "US",
        "Syfy",
        r#"[]"#,
    )
    .await;
    seed_episode(&engine, "2290", 1, 1, "Rising (1)", Some("2004-07-16")).await;
    seed_episode(&engine, "2290", 2, 1, "The Siege (3)", Some("2005-07-15")).await;
    engine.add_to_watchlist("2290").await.unwrap();

    // Non-watchlist back-catalogue show (Peep Show, 2003) -> stays excluded
    seed_show(
        &engine,
        "815",
        "Peep Show",
        Some("tt0387764"),
        2003,
        "GB",
        "Channel 4",
        r#"["now_tv"]"#,
    )
    .await;
    seed_episode(&engine, "815", 1, 1, "Warring Factions", Some("2003-09-19")).await;

    // Ongoing TVMaze show (Unforgotten, S07E01)
    seed_show(
        &engine,
        "62505",
        "Unforgotten",
        Some("tt4192812"),
        2015,
        "GB",
        "ITV1",
        r#"["itvx"]"#,
    )
    .await;
    seed_episode(&engine, "62505", 7, 1, "Episode 1", Some("2027-01-03")).await;
    engine
        .insert_schedule_items(&[ScheduleItem {
            id: "tvmaze_3856474".into(),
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
            show_id: Some("62505".into()),
        }])
        .await
        .unwrap();

    let json = r#"{
        "changes": [
            {
                "changeType": "upcoming",
                "itemType": "episode",
                "showId": "sga",
                "showType": "series",
                "season": 1,
                "episode": 1,
                "service": { "id": "now", "name": "NOW" },
                "streamingOptionType": "subscription",
                "timestamp": 1798675200
            },
            {
                "changeType": "upcoming",
                "itemType": "episode",
                "showId": "sga",
                "showType": "series",
                "season": 2,
                "episode": 1,
                "service": { "id": "now", "name": "NOW" },
                "streamingOptionType": "subscription",
                "timestamp": 1798675200
            },
            {
                "changeType": "upcoming",
                "itemType": "episode",
                "showId": "peep",
                "showType": "series",
                "season": 1,
                "episode": 1,
                "service": { "id": "now", "name": "NOW" },
                "streamingOptionType": "subscription",
                "timestamp": 1798416000
            }
        ],
        "shows": {
            "sga": { "id": "sga", "tmdbId": "tv/2290", "title": "Stargate Atlantis", "firstAirYear": 2004, "lastAirYear": 2009 },
            "peep": { "id": "peep", "tmdbId": "tv/815", "title": "Peep Show", "firstAirYear": 2003, "lastAirYear": 2015 }
        },
        "hasMore": false
    }"#;

    let page = StreamingAvailabilityParser::parse_changes_page(json).unwrap();
    engine
        .replace_streaming_upcoming_drops("GB", &page.drops, "2026-12-27T12:00:00Z")
        .await
        .unwrap();

    // Before watching: Stargate Atlantis surfaces S01E01 (2 eps total) + Unforgotten; Peep Show excluded
    let drops = engine.get_upcoming_drops_from("2026-12-27").await.unwrap();
    assert!(!drops.iter().any(|d| d.show_title == "Peep Show"));
    assert!(drops.iter().any(|d| d.show_title == "Unforgotten"));
    let sga_drop = drops
        .iter()
        .find(|d| d.show_title == "Stargate Atlantis")
        .unwrap();
    assert_eq!(sga_drop.season_number, 1);
    assert_eq!(sga_drop.episode_number, 1);
    assert_eq!(sga_drop.total_episodes_in_window, 2);
    assert_eq!(sga_drop.provider_id, "sky_tv");

    let premieres = engine
        .get_upcoming_premieres_from("2026-12-27")
        .await
        .unwrap();
    assert!(premieres
        .iter()
        .any(|p| p.show_title == "Stargate Atlantis"));

    let sched = engine.get_filtered_schedule().await.unwrap();
    assert_eq!(
        sched
            .iter()
            .filter(|s| s.show_title == "Stargate Atlantis")
            .count(),
        2
    );
    assert!(sched.iter().any(|s| s.show_title == "Unforgotten"));
    assert!(!sched.iter().any(|s| s.show_title == "Peep Show"));

    // Mark Stargate Atlantis S01E01 watched -> Home advances to S02E01; Premieres drops it; Schedule keeps only S02E01
    let pool = engine.pool().await.unwrap();
    sqlx::query("INSERT INTO user_watch_history (show_id, season_number, episode_number) VALUES ('2290', 1, 1)")
        .execute(&pool)
        .await
        .unwrap();

    let drops_after_s1 = engine.get_upcoming_drops_from("2026-12-27").await.unwrap();
    let sga_s2 = drops_after_s1
        .iter()
        .find(|d| d.show_title == "Stargate Atlantis")
        .unwrap();
    assert_eq!(sga_s2.season_number, 2);
    assert_eq!(sga_s2.episode_number, 1);
    assert_eq!(sga_s2.total_episodes_in_window, 1);

    let premieres_after_s1 = engine
        .get_upcoming_premieres_from("2026-12-27")
        .await
        .unwrap();
    assert!(!premieres_after_s1
        .iter()
        .any(|p| p.show_title == "Stargate Atlantis"));

    let sched_after_s1 = engine.get_filtered_schedule().await.unwrap();
    let sga_sched: Vec<_> = sched_after_s1
        .iter()
        .filter(|s| s.show_title == "Stargate Atlantis")
        .collect();
    assert_eq!(sga_sched.len(), 1);
    assert_eq!(sga_sched[0].season_number, 2);

    // Mark Stargate Atlantis S02E01 & Unforgotten S07E01 watched -> both disappear from Home & Schedule
    sqlx::query(
        "INSERT INTO user_watch_history (show_id, season_number, episode_number) VALUES ('2290', 2, 1), ('62505', 7, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(engine
        .get_upcoming_drops_from("2026-12-27")
        .await
        .unwrap()
        .is_empty());
    assert!(engine
        .get_upcoming_premieres_from("2026-12-27")
        .await
        .unwrap()
        .is_empty());
    assert!(engine.get_filtered_schedule().await.unwrap().is_empty());
}
