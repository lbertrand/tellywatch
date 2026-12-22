use std::collections::HashSet;

use engine::{ShowAvailabilityStore, ShowDetailStore, SqliteEngine, StorageEngine, WatchlistStore};
use shared::models::{
    AvailabilityBadge, DateSource, EpisodeRecord, NextEpisodeAirInfo, RegionalDate, RichShowDetail,
    SeasonSummary, WatchCategory,
};
use tempfile::TempDir;

async fn setup_engine() -> (TempDir, SqliteEngine) {
    let dir = TempDir::new().expect("create tempdir");
    let db_path = dir.path().join("availability_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SQLite engine");
    (dir, engine)
}

async fn seed_enabled_providers(engine: &SqliteEngine, enabled: &[&str], disabled: &[&str]) {
    let pool = engine.pool().await.expect("pool initialized");
    let all_known = [
        ("bbc_iplayer", "BBC iPlayer", "free_to_air"),
        ("itvx", "ITVX", "free_to_air"),
        ("channel4", "Channel 4", "free_to_air"),
        ("channel5", "Channel 5", "free_to_air"),
        ("netflix_uk", "Netflix UK", "subscription"),
        ("prime_video_uk", "Prime Video UK", "subscription"),
        ("disney_plus_uk", "Disney+ UK", "subscription"),
        ("apple_tv_plus", "Apple TV+", "subscription"),
        ("paramount_plus", "Paramount+", "subscription"),
        ("sky_tv", "Sky TV", "subscription"),
        ("now_tv", "NOW", "subscription"),
    ];
    for (id, name, ptype) in all_known {
        sqlx::query(
            "INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES (?, ?, ?)",
        )
        .bind(id)
        .bind(name)
        .bind(ptype)
        .execute(&pool)
        .await
        .unwrap();
    }
    for id in enabled {
        sqlx::query(
            "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES (?, 1)",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    }
    for id in disabled {
        sqlx::query(
            "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES (?, 0)",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    }
}

#[allow(clippy::too_many_arguments)]
async fn seed_show(
    engine: &SqliteEngine,
    id: &str,
    title: &str,
    origin_country: Option<&str>,
    original_network: Option<&str>,
    status: &str,
    providers: &[&str],
    next_ep: Option<NextEpisodeAirInfo>,
    seasons: &[SeasonSummary],
    episodes: &[EpisodeRecord],
) {
    let detail = RichShowDetail {
        id: id.to_string(),
        title: title.to_string(),
        origin_country: origin_country.map(str::to_string),
        original_network: original_network.map(str::to_string),
        status: Some(status.to_string()),
        provider_ids: providers.iter().map(|s| (*s).to_string()).collect(),
        next_episode_to_air: next_ep,
        is_hydrated: true,
        ..Default::default()
    };
    engine
        .upsert_rich_show_detail(&detail, seasons, episodes)
        .await
        .expect("upsert rich show detail");

    let pool = engine.pool().await.unwrap();
    for pid in providers {
        sqlx::query(
            "INSERT OR REPLACE INTO show_providers (show_id, provider_id, provider_name, url, region) VALUES (?, ?, ?, ?, 'GB')",
        )
        .bind(id)
        .bind(pid)
        .bind(pid)
        .bind(format!("https://example.com/{id}/{pid}"))
        .execute(&pool)
        .await
        .unwrap();
    }
    engine
        .add_to_watchlist(id)
        .await
        .expect("add show to watchlist");
}

fn ep(show_id: &str, s: u32, e: u32, name: &str, air_date: Option<&str>) -> EpisodeRecord {
    EpisodeRecord {
        show_id: show_id.to_string(),
        season_number: s,
        episode_number: e,
        name: name.to_string(),
        air_date: air_date.map(str::to_string),
        ..Default::default()
    }
}

#[tokio::test]
async fn sqlite_availability_unifies_all_real_world_show_cases_and_batches() {
    let (_dir, engine) = setup_engine().await;
    let pool = engine.pool().await.unwrap();

    seed_enabled_providers(
        &engine,
        &[
            "bbc_iplayer",
            "itvx",
            "netflix_uk",
            "prime_video_uk",
            "disney_plus_uk",
            "paramount_plus",
            "sky_tv",
        ],
        &["now_tv"],
    )
    .await;

    let date_today: String = sqlx::query_scalar("SELECT DATE('now')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let date_past_12: String = sqlx::query_scalar("SELECT DATE('now', '-12 days')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let date_past_30: String = sqlx::query_scalar("SELECT DATE('now', '-30 days')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let date_future_5: String = sqlx::query_scalar("SELECT DATE('now', '+5 days')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let date_future_48: String = sqlx::query_scalar("SELECT DATE('now', '+48 days')")
        .fetch_one(&pool)
        .await
        .unwrap();

    // 1. High Potential (226637): US / ABC / disney_plus_uk -> AiringSoon + CaughtUp
    seed_show(
        &engine,
        "226637",
        "High Potential",
        Some("US"),
        Some("ABC"),
        "Returning Series",
        &["disney_plus_uk"],
        Some(NextEpisodeAirInfo {
            season_number: 3,
            episode_number: 1,
            name: "Garage Band".into(),
            air_date: date_future_48.clone(),
            ..Default::default()
        }),
        &[],
        &[
            ep("226637", 1, 1, "Pilot", Some("2024-09-17")),
            ep("226637", 2, 1, "S2E1", Some("2025-09-16")),
            ep("226637", 3, 1, "Garage Band", Some(&date_future_48)),
        ],
    )
    .await;
    engine.set_season_watched("226637", 1, true).await.unwrap();
    engine.set_season_watched("226637", 2, true).await.unwrap();

    // 2. Lioness (113962): US / Paramount+ / [paramount_plus, itvx] -> AvailableNow { in_progress: true }
    seed_show(
        &engine,
        "113962",
        "Lioness",
        Some("US"),
        Some("Paramount+"),
        "Returning Series",
        &["paramount_plus", "itvx"],
        None,
        &[],
        &[
            ep("113962", 1, 1, "S1E1", Some("2023-07-23")),
            ep("113962", 2, 1, "S2E1", Some("2024-10-27")),
            ep(
                "113962",
                3,
                1,
                "The Spider and the Fly",
                Some(&date_past_30),
            ),
        ],
    )
    .await;
    engine.set_season_watched("113962", 1, true).await.unwrap();
    engine.set_season_watched("113962", 2, true).await.unwrap();

    // 3. Murdoch Mysteries (12786): CA / CBC Television / sky_tv -> S19 BackCatalogue, S20 Unconfirmed, no Sky banner
    seed_show(
        &engine,
        "12786",
        "Murdoch Mysteries",
        Some("CA"),
        Some("CBC Television"),
        "Returning Series",
        &["sky_tv"],
        Some(NextEpisodeAirInfo {
            season_number: 20,
            episode_number: 5,
            name: "Upcoming CA Ep".into(),
            air_date: date_future_5.clone(),
            ..Default::default()
        }),
        &[],
        &[
            ep("12786", 19, 1, "S19E1", Some("2025-10-06")),
            ep("12786", 20, 1, "The Maltese Falconer", Some(&date_past_30)),
        ],
    )
    .await;
    engine.set_season_watched("12786", 19, true).await.unwrap();

    // 4. Return to Paradise (244978): AU / BBC One / bbc_iplayer -> AvailableNow, no future release
    seed_show(
        &engine,
        "244978",
        "Return to Paradise",
        Some("AU"),
        Some("BBC One"),
        "Returning Series",
        &["bbc_iplayer"],
        None,
        &[],
        &[
            ep("244978", 1, 1, "S1E1", Some("2024-11-01")),
            ep("244978", 3, 1, "S3E1", Some(&date_past_12)),
        ],
    )
    .await;
    engine.set_season_watched("244978", 1, true).await.unwrap();

    // 5. The Rings of Power (84773): US / Prime Video / prime_video_uk + Season 0 special ignored + TODAY drop
    seed_show(
        &engine,
        "84773",
        "The Rings of Power",
        Some("US"),
        Some("Amazon"),
        "Returning Series",
        &["prime_video_uk"],
        None,
        &[],
        &[
            ep("84773", 0, 1, "Behind the Scenes", Some("2022-09-01")),
            ep("84773", 1, 1, "S1E1", Some("2022-09-02")),
            ep("84773", 3, 1, "S3E1", Some(&date_past_12)),
            ep("84773", 3, 2, "S3E2", Some(&date_today)),
        ],
    )
    .await;
    engine.set_season_watched("84773", 1, true).await.unwrap();

    // 6. Dept. Q (245703): GB / Netflix / netflix_uk + TBA null-date stub S2E1
    seed_show(
        &engine,
        "245703",
        "Dept. Q",
        Some("GB"),
        Some("Netflix"),
        "Returning Series",
        &["netflix_uk"],
        None,
        &[],
        &[
            ep("245703", 1, 1, "S1E1", Some("2025-05-29")),
            ep("245703", 2, 1, "Episode 1", None),
        ],
    )
    .await;
    engine.set_season_watched("245703", 1, true).await.unwrap();

    // 7. The Gilded Age (81723): US / HBO / sky_tv + S0 ignored + S4 unconfirmed
    seed_show(
        &engine,
        "81723",
        "The Gilded Age",
        Some("US"),
        Some("HBO"),
        "Returning Series",
        &["sky_tv"],
        Some(NextEpisodeAirInfo {
            season_number: 4,
            episode_number: 3,
            name: "Future HBO Ep".into(),
            air_date: date_future_5.clone(),
            ..Default::default()
        }),
        &[],
        &[
            ep("81723", 0, 1, "Recap Special", Some("2024-01-01")),
            ep("81723", 3, 1, "S3E1", Some("2025-06-22")),
            ep("81723", 4, 1, "Ring the Bells", Some(&date_past_30)),
        ],
    )
    .await;
    engine.set_season_watched("81723", 3, true).await.unwrap();

    // 8. NotOnYourServices: carried only on disabled now_tv
    seed_show(
        &engine,
        "99001",
        "Now Only Show",
        Some("GB"),
        None,
        "Returning Series",
        &["now_tv"],
        None,
        &[],
        &[ep("99001", 1, 1, "Ep 1", Some(&date_past_12))],
    )
    .await;

    // 9. Ended show with unwatched S0 special -> Completed!
    seed_show(
        &engine,
        "1396",
        "Breaking Bad",
        Some("US"),
        Some("AMC"),
        "Ended",
        &["netflix_uk"],
        None,
        &[],
        &[
            ep("1396", 0, 1, "Special", Some("2013-01-01")),
            ep("1396", 1, 1, "Pilot", Some("2008-01-20")),
        ],
    )
    .await;
    engine.set_series_watched("1396", true).await.unwrap();

    // Batch lookup must match single lookups and cover every show cleanly
    let all_ids = vec![
        "226637".to_string(),
        "113962".to_string(),
        "12786".to_string(),
        "244978".to_string(),
        "84773".to_string(),
        "245703".to_string(),
        "81723".to_string(),
        "99001".to_string(),
        "1396".to_string(),
    ];
    let batch = engine
        .get_show_availability_batch(&all_ids)
        .await
        .expect("batch availability");
    assert_eq!(batch.len(), all_ids.len());
    for id in &all_ids {
        let single = engine.get_show_availability(id).await.expect("single");
        assert_eq!(&single, batch.get(id).unwrap(), "mismatch on {id}");
    }

    // High Potential assertions
    let hp = &batch["226637"];
    assert_eq!(
        hp.category,
        WatchCategory::AiringSoon {
            date: date_future_48.clone()
        }
    );
    assert_eq!(hp.badge, AvailabilityBadge::Drops(date_future_48.clone()));
    assert!(hp.is_caught_up);
    assert!(!hp.lacks_confirmed_uk_schedule);
    assert_eq!(hp.progress.percentage, 100.0);
    let hp_detail = engine.get_show_detail("226637").await.unwrap().unwrap();
    assert_eq!(
        hp_detail
            .next_episode_to_air
            .as_ref()
            .and_then(|n| n.network_name.as_deref()),
        Some("Disney+ UK")
    );

    // Lioness assertions (watchlists + continue watching + season 3 air date preserved)
    let lion = &batch["113962"];
    assert_eq!(
        lion.category,
        WatchCategory::AvailableNow { in_progress: true }
    );
    assert_eq!(lion.badge, AvailabilityBadge::AvailableNow);
    assert!(!lion.is_caught_up);
    let lion_seasons = engine.get_show_seasons("113962").await.unwrap();
    let s3_ep1 = &lion_seasons
        .iter()
        .find(|s| s.season_number == 3)
        .unwrap()
        .episodes[0];
    assert_eq!(s3_ep1.air_date.as_deref(), Some(date_past_30.as_str()));

    // Murdoch Mysteries assertions (card + detail alignment: NO fake Sky TV banner!)
    let murdoch = &batch["12786"];
    assert_eq!(
        murdoch.category,
        WatchCategory::AwaitingUkDate { in_progress: true }
    );
    assert!(matches!(
        murdoch.badge,
        AvailabilityBadge::OriginDateFallback {
            ref origin_country,
            has_aired: true,
            ..
        } if origin_country == "CA"
    ));
    assert!(murdoch.is_caught_up);
    assert!(murdoch.lacks_confirmed_uk_schedule);
    assert_eq!(murdoch.next_uk_release, None);
    assert!(matches!(
        murdoch.episode_status.get(&(19, 1)),
        Some(RegionalDate::Confirmed {
            source: DateSource::BackCatalogue,
            ..
        })
    ));
    let murdoch_detail = engine.get_show_detail("12786").await.unwrap().unwrap();
    assert_eq!(murdoch_detail.next_episode_to_air, None);

    // Return to Paradise assertions
    let rtp = &batch["244978"];
    assert_eq!(
        rtp.category,
        WatchCategory::AvailableNow { in_progress: true }
    );
    assert!(!rtp.lacks_confirmed_uk_schedule);
    assert_eq!(rtp.next_uk_release, None);

    // Rings of Power assertions (Season 0 ignored + today release S3E2 for hero)
    let rop = &batch["84773"];
    assert_eq!(
        rop.next_to_watch
            .as_ref()
            .map(|e| (e.season_number, e.episode_number)),
        Some((3, 1))
    );
    assert_eq!(
        rop.next_uk_release
            .as_ref()
            .map(|e| (e.season_number, e.episode_number)),
        Some((3, 2))
    );

    // Dept. Q assertions (TBA stub ignored -> CaughtUp 100%)
    let dq = &batch["245703"];
    assert_eq!(dq.category, WatchCategory::CaughtUp);
    assert_eq!(dq.badge, AvailabilityBadge::CaughtUp);
    assert!(dq.is_caught_up);
    assert_eq!(dq.next_to_watch, None);

    // The Gilded Age assertions (S4 Unconfirmed, no Sky banner)
    let gilded = &batch["81723"];
    assert_eq!(
        gilded.category,
        WatchCategory::AwaitingUkDate { in_progress: true }
    );
    assert!(gilded.is_caught_up);
    assert!(gilded.lacks_confirmed_uk_schedule);
    assert_eq!(
        engine
            .get_show_detail("81723")
            .await
            .unwrap()
            .unwrap()
            .next_episode_to_air,
        None
    );

    // NotOnYourServices + Completed assertions
    assert_eq!(
        batch["99001"].category,
        WatchCategory::NotOnYourServices { in_progress: false }
    );
    assert_eq!(batch["1396"].category, WatchCategory::Completed);

    // Home "Up Next" (`get_continue_watching`) must ONLY contain AvailableNow { in_progress: true } shows
    use engine::DashboardStore;
    let cw = engine
        .get_continue_watching()
        .await
        .expect("continue watching");
    let cw_ids: HashSet<&str> = cw.iter().map(|e| e.show_id.as_str()).collect();
    assert!(cw_ids.contains("113962"), "Lioness must appear in Up Next");
    assert!(
        cw_ids.contains("244978"),
        "Return to Paradise must appear in Up Next"
    );
    assert!(
        cw_ids.contains("84773"),
        "Rings of Power must appear in Up Next"
    );
    assert!(
        !cw_ids.contains("226637"),
        "High Potential (future S3E1) must NOT appear in Up Next"
    );
    assert!(
        !cw_ids.contains("12786"),
        "Murdoch Mysteries (UK unconfirmed) must NOT appear in Up Next"
    );
    assert!(
        !cw_ids.contains("245703"),
        "Dept. Q (TBA caught up) must NOT appear in Up Next"
    );
    assert!(
        !cw_ids.contains("81723"),
        "The Gilded Age (UK unconfirmed) must NOT appear in Up Next"
    );
    assert!(
        !cw_ids.contains("99001"),
        "Disabled provider show must NOT appear in Up Next"
    );
    assert!(
        !cw_ids.contains("1396"),
        "Ended/Completed Breaking Bad must NOT appear in Up Next"
    );

    // 10. Ahsoka (114461), ONE PIECE (111110), Unstarted BackCatalogue, and Channel 5 ("5") schedule alias
    let date_future_63: String = sqlx::query_scalar("SELECT DATE('now', '+63 days')")
        .fetch_one(&pool)
        .await
        .unwrap();
    seed_show(
        &engine,
        "114461",
        "Ahsoka",
        Some("US"),
        Some("Disney+"),
        "Returning Series",
        &["disney_plus_uk"],
        None,
        &[],
        &[
            ep("114461", 0, 1, "Special", Some("2023-08-22")),
            ep("114461", 1, 1, "Part One", Some("2023-08-22")),
            ep("114461", 2, 1, "Episode 1", Some(&date_future_63)),
        ],
    )
    .await;
    engine.set_season_watched("114461", 1, true).await.unwrap();

    seed_show(
        &engine,
        "111110",
        "ONE PIECE",
        Some("US"),
        Some("Netflix"),
        "Returning Series",
        &["netflix_uk"],
        None,
        &[],
        &[
            ep("111110", 1, 1, "Romance Dawn", Some("2023-08-31")),
            ep("111110", 2, 1, "S2E1", Some("2026-03-10")),
            ep("111110", 3, 1, "S3 TBA Stub", None),
        ],
    )
    .await;
    engine.set_season_watched("111110", 1, true).await.unwrap();
    engine.set_season_watched("111110", 2, true).await.unwrap();

    // Unstarted foreign back-catalogue + Channel 5 alias "5"
    sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('5', 'Channel 5', 'free_to_air')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('5', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();
    seed_show(
        &engine,
        "20101",
        "Foreign BackCatalogue",
        Some("CA"),
        Some("CBC"),
        "Returning Series",
        &["sky_tv", "channel5"],
        None,
        &[],
        &[
            ep("20101", 1, 1, "BackCat Ep 1", Some(&date_past_30)),
            ep("20101", 2, 1, "Latest Ep 1", Some(&date_past_12)),
        ],
    )
    .await;

    let extra = engine
        .get_show_availability_batch(&["114461".into(), "111110".into(), "20101".into()])
        .await
        .unwrap();
    assert_eq!(
        extra["114461"].category,
        WatchCategory::AiringSoon {
            date: date_future_63
        }
    );
    assert!(extra["114461"].is_caught_up);
    assert_eq!(extra["111110"].category, WatchCategory::CaughtUp);
    assert_eq!(extra["111110"].badge, AvailabilityBadge::CaughtUp);
    assert_eq!(
        extra["20101"].category,
        WatchCategory::AvailableNow { in_progress: false }
    );
}

#[tokio::test]
async fn audit_live_tellywatch_db_when_present() {
    let Some(raw_path) = std::env::var_os("TELLYWATCH_AUDIT_DB_PATH") else {
        eprintln!("Skipping live DB audit: TELLYWATCH_AUDIT_DB_PATH not set");
        return;
    };
    let live_db = std::path::PathBuf::from(raw_path);
    if !live_db.exists() {
        eprintln!(
            "Skipping live DB audit: {} not accessible in current environment",
            live_db.display()
        );
        return;
    }

    // Copy to isolated TempDir so the live database is never opened for writes or migrations.
    let dir = TempDir::new().expect("create tempdir");
    let copied_db = dir.path().join("tellywatch-audit.db");
    std::fs::copy(&live_db, &copied_db).expect("copy live db");
    for suffix in ["-wal", "-shm"] {
        let src = std::path::PathBuf::from(format!("{}{suffix}", live_db.display()));
        if src.exists() {
            let dst = dir.path().join(format!("tellywatch-audit.db{suffix}"));
            let _ = std::fs::copy(&src, &dst);
        }
    }

    let engine = SqliteEngine::new(&copied_db);
    engine
        .initialize()
        .await
        .expect("initialize copied audit db");
    let entries = engine.get_watchlist().await.expect("load watchlist");
    eprintln!("Live DB audit loaded {} watchlist shows", entries.len());

    let by_id: std::collections::HashMap<String, _> = entries
        .into_iter()
        .map(|e| (e.show_id.clone(), e))
        .collect();

    for id in [
        "226637", "113962", "12786", "244978", "84773", "114461", "245703", "111110", "81723",
    ] {
        if let Some(entry) = by_id.get(id) {
            let avail = entry.availability.as_ref().expect("availability populated");
            eprintln!(
                "AUDIT {} ({}) -> category={:?}, badge={:?}, caught_up={}, lacks_uk={}, next_to_watch={:?}, next_uk_release={:?}, pct={:.1}%",
                entry.show_id,
                entry.title,
                avail.category,
                avail.badge,
                avail.is_caught_up,
                avail.lacks_confirmed_uk_schedule,
                avail.next_to_watch.as_ref().map(|n| (n.season_number, n.episode_number, &n.regional_date)),
                avail.next_uk_release.as_ref().map(|n| (n.season_number, n.episode_number, &n.air_date, &n.network_name)),
                avail.progress.percentage
            );
        }
    }

    if let Some(hp) = by_id.get("226637").and_then(|e| e.availability.as_ref()) {
        assert!(
            !hp.is_up_next_ready(),
            "High Potential must NOT be in Up Next"
        );
    }
    if let Some(murdoch) = by_id.get("12786").and_then(|e| e.availability.as_ref()) {
        assert!(
            !murdoch.is_up_next_ready(),
            "Murdoch Mysteries must NOT be in Up Next"
        );
        assert!(
            murdoch.next_uk_release.is_none(),
            "Murdoch Mysteries must have NO fake Sky TV release"
        );
    }
    if let Some(lioness) = by_id.get("113962").and_then(|e| e.availability.as_ref()) {
        assert!(
            lioness.is_up_next_ready(),
            "Lioness must be in Up Next on Paramount+"
        );
        assert!(
            !lioness.is_caught_up,
            "Lioness with unwatched S3 must NOT be Caught Up"
        );
    }
    if let Some(dq) = by_id.get("245703").and_then(|e| e.availability.as_ref()) {
        assert_eq!(
            dq.category,
            WatchCategory::CaughtUp,
            "Dept. Q TBA stub must be CaughtUp"
        );
    }
    if let Some(op) = by_id.get("111110").and_then(|e| e.availability.as_ref()) {
        assert_eq!(
            op.category,
            WatchCategory::CaughtUp,
            "ONE PIECE TBA stub must be CaughtUp"
        );
    }
}

#[tokio::test]
async fn dig_290826_epg_sky_comedy_populates_provider_ids_on_watchlist_and_detail() {
    let (_dir, engine) = setup_engine().await;
    seed_enabled_providers(&engine, &["sky_tv"], &[]).await;

    let (past_date,): (String,) = sqlx::query_as("SELECT DATE('now', '-10 days')")
        .fetch_one(&engine.pool().await.unwrap())
        .await
        .unwrap();
    let (epg_date,): (String,) = sqlx::query_as("SELECT DATE('now')")
        .fetch_one(&engine.pool().await.unwrap())
        .await
        .unwrap();

    seed_show(
        &engine,
        "290826",
        "DIG",
        Some("US"),
        Some("Peacock"),
        "Returning Series",
        &[],
        None,
        &[],
        &[ep("290826", 1, 1, "Pilot", Some(&past_date))],
    )
    .await;

    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT INTO epg_programmes (channel_id, channel_name, provider_id, title, normalized_title, season_number, episode_number, start_utc, stop_utc, uk_air_date, uk_air_time) \
         VALUES ('skycomedy.uk', 'Sky Comedy', 'sky_tv', 'Dig', 'dig', 1, 1, ?, ?, ?, '03:10')",
    )
    .bind(format!("{epg_date}T03:10:00Z"))
    .bind(format!("{epg_date}T03:50:00Z"))
    .bind(&epg_date)
    .execute(&pool)
    .await
    .unwrap();

    let watchlist = engine.get_watchlist().await.expect("load watchlist");
    let dig_entry = watchlist
        .into_iter()
        .find(|e| e.show_id == "290826")
        .expect("DIG must be in watchlist");
    assert_eq!(dig_entry.provider_ids, vec!["sky_tv".to_string()]);

    let detail = engine
        .get_show_detail("290826")
        .await
        .expect("load detail")
        .expect("DIG detail must exist");
    assert_eq!(detail.provider_ids, vec!["sky_tv".to_string()]);
}

#[tokio::test]
async fn homonym_schedule_linked_to_uk_traitors_does_not_contaminate_us_traitors() {
    let (_dir, engine) = setup_engine().await;
    seed_enabled_providers(&engine, &["bbc_iplayer"], &[]).await;

    let (future_date,): (String,) = sqlx::query_as("SELECT DATE('now', '+5 days')")
        .fetch_one(&engine.pool().await.unwrap())
        .await
        .unwrap();

    seed_show(
        &engine,
        "215307",
        "The Traitors",
        Some("GB"),
        Some("BBC One"),
        "Returning Series",
        &["bbc_iplayer"],
        None,
        &[],
        &[ep("215307", 5, 1, "Episode 1", Some(&future_date))],
    )
    .await;

    seed_show(
        &engine,
        "215943",
        "The Traitors",
        Some("US"),
        Some("NBC"),
        "Returning Series",
        &[],
        None,
        &[],
        &[ep("215943", 5, 1, "US Episode 1", None)],
    )
    .await;

    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT INTO schedule_items (id, show_title, episode_title, season_number, episode_number, air_date, air_time, provider_id, is_free_to_air, network_name, show_id) \
         VALUES ('tvmaze_uk_traitors', 'The Traitors', 'Episode 1', 5, 1, ?, '20:00', 'bbc_iplayer', 1, 'BBC One', '215307')",
    )
    .bind(&future_date)
    .execute(&pool)
    .await
    .unwrap();

    let us_avail = engine
        .get_show_availability("215943")
        .await
        .expect("load US Traitors availability");
    assert_eq!(
        us_avail.next_uk_release, None,
        "UK Traitors schedule (215307) must not leak into US Traitors (215943)"
    );
    assert!(
        us_avail.watch_on.is_empty(),
        "US Traitors must not inherit BBC iPlayer from UK Traitors schedule: {:?}",
        us_avail.watch_on
    );

    let uk_avail = engine
        .get_show_availability("215307")
        .await
        .expect("load UK Traitors availability");
    assert_eq!(
        uk_avail
            .next_uk_release
            .as_ref()
            .map(|r| r.air_date.as_str()),
        Some(future_date.as_str())
    );
}
