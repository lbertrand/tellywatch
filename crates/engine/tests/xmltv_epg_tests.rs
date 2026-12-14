use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::{http::StatusCode, routing::get, Router};
use engine::{
    EpgStore, ShowAvailabilityStore, ShowDetailStore, SqliteEngine, StorageEngine, WatchlistStore,
    XmltvEpgClient, DEFAULT_UK_XMLTV_EPG_URL,
};
use flate2::write::GzEncoder;
use flate2::Compression;
use shared::models::{AvailabilityBadge, DateSource, EpisodeRecord, RegionalDate, RichShowDetail};
use tempfile::TempDir;
use tokio::net::TcpListener;

#[tokio::test]
async fn xmltv_epg_sync_downloads_gz_stores_in_sqlite_and_resolves_sky_one_availability() {
    let dir = TempDir::new().unwrap();
    let engine = SqliteEngine::new(dir.path().join("epg_test.db"));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('sky_tv', 'Sky TV', 'subscription')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('sky_tv', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Seed S.W.A.T. Exiles (US / STARZ, no GB providers)
    let detail = RichShowDetail {
        id: "292742".into(),
        title: "S.W.A.T. Exiles".into(),
        origin_country: Some("US".into()),
        original_network: Some("STARZ".into()),
        status: Some("Returning Series".into()),
        is_hydrated: true,
        ..Default::default()
    };
    engine
        .upsert_rich_show_detail(
            &detail,
            &[],
            &[EpisodeRecord {
                show_id: "292742".into(),
                season_number: 1,
                episode_number: 1,
                name: "Clean Entry".into(),
                air_date: Some("2026-09-25".into()),
                ..Default::default()
            }],
        )
        .await
        .unwrap();

    // Build future XMLTV programme on Sky One (1 day ahead in UTC)
    let (tomorrow,): (String,) = sqlx::query_as("SELECT DATE('now', '+1 days')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let ymd = tomorrow.replace('-', "");

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="SkyOne.uk"><display-name>Sky One</display-name></channel>
  <programme start="{ymd}210000 +0000" stop="{ymd}220000 +0000" channel="SkyOne.uk">
    <title>New: S.W.A.T. Exiles</title>
    <sub-title>Clean Entry</sub-title>
    <episode-num system="xmltv_ns">0.0.0/1</episode-num>
  </programme>
</tv>"#
    );
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(xml.as_bytes()).unwrap();
    let gz_bytes = Arc::new(enc.finish().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));

    let gz_clone = gz_bytes.clone();
    let hits_clone = hits.clone();
    let app = Router::new().route(
        "/uk.xml.gz",
        get(move || {
            let body = gz_clone.clone();
            let counter = hits_clone.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                (StatusCode::OK, (*body).clone())
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let url = format!("http://{addr}/uk.xml.gz");
    let client = XmltvEpgClient::new();

    // First sync fetches from HTTP
    let count = client.sync_epg_feed(&url, &engine, false).await.unwrap();
    assert_eq!(count, 1);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // Second unforced sync respects 24h cooldown
    let count2 = client.sync_epg_feed(&url, &engine, false).await.unwrap();
    assert_eq!(count2, 1);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    let meta = engine.get_epg_sync_metadata().await.unwrap().unwrap();
    assert_eq!(meta.programme_count, 1);

    // Availability resolver picks up Tier 2 Sky One broadcast
    let avail = engine.get_show_availability("292742").await.unwrap();
    assert!(!avail.lacks_confirmed_uk_schedule);
    assert!(matches!(
        avail.badge,
        AvailabilityBadge::LinearBroadcast { ref channel, .. } if channel == "Sky One"
    ));
    assert!(matches!(
        avail.episode_status.get(&(1, 1)),
        Some(RegionalDate::Confirmed {
            source: DateSource::UkEpg,
            network_or_provider: Some(ref ch),
            ..
        }) if ch == "Sky One"
    ));

    // Schedule items include the Sky One broadcast
    let sched_items = engine.get_epg_schedule_items().await.unwrap();
    assert_eq!(sched_items.len(), 1);
    assert_eq!(sched_items[0].network_name.as_deref(), Some("Sky One"));
    assert_eq!(sched_items[0].show_id.as_deref(), Some("292742"));

    handle.abort();
}

#[test]
fn resolve_epg_url_defaults_for_uk_and_respects_overrides() {
    let client = XmltvEpgClient::new();
    assert_eq!(
        client.resolve_epg_url(None, "GB").as_deref(),
        Some(DEFAULT_UK_XMLTV_EPG_URL)
    );
    assert_eq!(
        client.resolve_epg_url(None, "uk").as_deref(),
        Some(DEFAULT_UK_XMLTV_EPG_URL)
    );
    assert_eq!(
        client
            .resolve_epg_url(Some("  https://custom.example/uk.xml.gz "), "GB")
            .as_deref(),
        Some("https://custom.example/uk.xml.gz")
    );
    assert_eq!(client.resolve_epg_url(None, "US"), None);
    assert_eq!(
        client
            .resolve_epg_url(Some("https://custom.example/us.xml"), "US")
            .as_deref(),
        Some("https://custom.example/us.xml")
    );
}

#[tokio::test]
async fn html_block_response_is_rejected_and_preserves_existing_epg_cache() {
    let dir = TempDir::new().unwrap();
    let engine = SqliteEngine::new(dir.path().join("epg_html_guard.db"));
    engine.initialize().await.unwrap();

    let (tomorrow,): (String,) = sqlx::query_as("SELECT DATE('now', '+1 days')")
        .fetch_one(&engine.pool().await.unwrap())
        .await
        .unwrap();
    let ymd = tomorrow.replace('-', "");

    let valid_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="SkyOne.uk"><display-name>Sky One.uk</display-name></channel>
  <programme start="{ymd}230000 +0000" stop="{ymd}235900 +0000" channel="SkyOne.uk">
    <title>S.W.A.T. Exiles</title>
  </programme>
</tv>"#
    );

    let serve_html = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let serve_html_clone = serve_html.clone();
    let xml_clone = valid_xml.clone();
    let app = Router::new().route(
        "/feed.xml",
        get(move || {
            let is_html = serve_html_clone.load(Ordering::SeqCst);
            let xml_body = xml_clone.clone();
            async move {
                if is_html {
                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
                        "<html><body>Blocked</body></html>".to_string(),
                    )
                } else {
                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "application/xml")],
                        xml_body,
                    )
                }
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let url = format!("http://{addr}/feed.xml");
    let client = XmltvEpgClient::new();

    // Seed valid cache first
    let count = client.sync_epg_feed(&url, &engine, true).await.unwrap();
    assert_eq!(count, 1);

    // Switch server to return an HTML block page; forced sync must fail and preserve cached item
    serve_html.store(true, Ordering::SeqCst);
    let err = client.sync_epg_feed(&url, &engine, true).await.unwrap_err();
    assert!(err.to_string().contains("HTML"));
    let meta = engine.get_epg_sync_metadata().await.unwrap().unwrap();
    assert_eq!(meta.programme_count, 1);

    handle.abort();
}

#[tokio::test]
async fn open_epg_show_level_programme_without_episode_num_resolves_swat_exiles() {
    let dir = TempDir::new().unwrap();
    let engine = SqliteEngine::new(dir.path().join("epg_open_epg.db"));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('sky_tv', 'Sky TV', 'subscription')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('sky_tv', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let detail = RichShowDetail {
        id: "292742".into(),
        title: "S.W.A.T. Exiles".into(),
        origin_country: Some("US".into()),
        original_network: Some("STARZ".into()),
        status: Some("Returning Series".into()),
        is_hydrated: true,
        ..Default::default()
    };
    engine
        .upsert_rich_show_detail(
            &detail,
            &[],
            &[
                EpisodeRecord {
                    show_id: "292742".into(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Clean Entry".into(),
                    air_date: Some("2026-09-25".into()),
                    overview: Some(
                        "Hondo Harrelson gets one shot at redemption: build an S.W.A.T. unit from LA's overlooked talent."
                            .into(),
                    ),
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "292742".into(),
                    season_number: 1,
                    episode_number: 5,
                    name: "Molotov Cocktail Attire".into(),
                    air_date: Some("2026-10-23".into()),
                    overview: Some(
                        "When a foreign dignitary is targeted in a hit hidden inside a protest scheme, the Exiles race to stop a deadly gala attack."
                            .into(),
                    ),
                    ..Default::default()
                },
            ],
        )
        .await
        .unwrap();

    let (tomorrow,): (String,) = sqlx::query_as("SELECT DATE('now', '+1 days')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let ymd = tomorrow.replace('-', "");

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="SkyOne.uk"><display-name>Sky One.uk</display-name></channel>
  <programme start="{ymd}230000 +0000" stop="{ymd}235900 +0000" channel="SkyOne.uk">
    <title>S.W.A.T. Exiles</title>
    <desc>When a foreign dignitary is targeted in a hit hidden inside a protest scheme, the Exiles race to stop a deadly gala attack.</desc>
  </programme>
</tv>"#
    );

    let app = Router::new().route("/uk.xml", get(move || async move { xml.clone() }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = XmltvEpgClient::new();
    let count = client
        .sync_epg_feed(&format!("http://{addr}/uk.xml"), &engine, true)
        .await
        .unwrap();
    assert_eq!(count, 1);

    let avail = engine.get_show_availability("292742").await.unwrap();
    assert!(!avail.lacks_confirmed_uk_schedule);
    assert!(matches!(
        avail.episode_status.get(&(1, 5)),
        Some(RegionalDate::Confirmed {
            source: DateSource::UkEpg,
            network_or_provider: Some(ref ch),
            ..
        }) if ch == "Sky One"
    ));
    assert!(matches!(
        avail.episode_status.get(&(1, 1)),
        Some(RegionalDate::Confirmed {
            source: DateSource::BackCatalogue,
            network_or_provider: Some(ref ch),
            ..
        }) if ch == "Sky One"
    ));
    let sched_items = engine.get_epg_schedule_items().await.unwrap();
    assert_eq!(sched_items.len(), 1);
    assert_eq!(sched_items[0].show_id.as_deref(), Some("292742"));
    assert_eq!(sched_items[0].season_number, 1);
    assert_eq!(sched_items[0].episode_number, 5);

    handle.abort();
}

#[tokio::test]
async fn murdoch_mysteries_alibi_daytime_repeat_does_not_confirm_s20e1() {
    let dir = TempDir::new().unwrap();
    let engine = SqliteEngine::new(dir.path().join("epg_murdoch.db"));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('sky_tv', 'Sky TV', 'subscription')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('sky_tv', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let detail = RichShowDetail {
        id: "12786".into(),
        title: "Murdoch Mysteries".into(),
        origin_country: Some("CA".into()),
        original_network: Some("CBC Television".into()),
        status: Some("Returning Series".into()),
        provider_ids: vec!["sky_tv".into()],
        is_hydrated: true,
        ..Default::default()
    };
    engine
        .upsert_rich_show_detail(
            &detail,
            &[],
            &[
                EpisodeRecord {
                    show_id: "12786".into(),
                    season_number: 19,
                    episode_number: 1,
                    name: "Prior Season Ep".into(),
                    air_date: Some("2025-10-06".into()),
                    overview: Some("Murdoch solves a crime at the railway station.".into()),
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "12786".into(),
                    season_number: 20,
                    episode_number: 1,
                    name: "Future Case".into(),
                    air_date: Some("2026-10-05".into()),
                    overview: Some(
                        "Murdoch investigates a mysterious disappearance at a Toronto university robotics exhibition."
                            .into(),
                    ),
                    ..Default::default()
                },
            ],
        )
        .await
        .unwrap();
    engine.set_season_watched("12786", 19, true).await.unwrap();

    let (today,): (String,) = sqlx::query_as("SELECT DATE('now')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let ymd = today.replace('-', "");

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="UandAlibi.uk"><display-name>U&amp;Alibi.uk</display-name></channel>
  <programme start="{ymd}080000 +0000" stop="{ymd}090000 +0000" channel="UandAlibi.uk">
    <title>Murdoch Mysteries</title>
    <desc>After Ogden is sentenced to three years in prison for the death of an alderman's wife, Murdoch pursues the cocky politician with a vengeance.</desc>
  </programme>
  <programme start="{ymd}150000 +0000" stop="{ymd}160000 +0000" channel="UandAlibi.uk">
    <title>Murdoch Mysteries</title>
    <desc>Murdoch suspects that an art dealer's murder is linked to a cache of erotic drawings.</desc>
  </programme>
</tv>"#
    );

    let app = Router::new().route("/alibi.xml", get(move || async move { xml.clone() }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = XmltvEpgClient::new();
    let count = client
        .sync_epg_feed(&format!("http://{addr}/alibi.xml"), &engine, true)
        .await
        .unwrap();
    assert_eq!(count, 2);

    let avail = engine.get_show_availability("12786").await.unwrap();
    assert!(avail.lacks_confirmed_uk_schedule);
    assert!(avail.next_uk_release.is_none());
    assert!(matches!(
        avail.episode_status.get(&(20, 1)),
        Some(RegionalDate::OriginDateOnly { .. })
    ));

    handle.abort();
}
