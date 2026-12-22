use engine::mock::MockScheduleStore;
use engine::sqlite::SqliteEngine;
use engine::traits::{ScheduleStore, StorageEngine, SubscriptionStore};
use shared::models::ScheduleItem;

#[tokio::test]
async fn test_schedule_store_insert_and_get_filtered_schedule() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_schedule.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let items = vec![
        ScheduleItem {
            id: "sched_1".into(),
            show_title: "Doctor Who".into(),
            episode_title: "Space Babies".into(),
            season_number: 14,
            episode_number: 1,
            air_date: "2024-05-11".into(),
            air_time: "19:00".into(),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            is_free_to_air: true,
            deep_link: Some("https://www.bbc.co.uk/iplayer/episode/1".into()),
            poster_url: Some("https://images.tvmaze.com/docwho.jpg".into()),
            description: None,
            network_name: None,
            show_id: None,
        },
        ScheduleItem {
            id: "sched_2".into(),
            show_title: "House of the Dragon".into(),
            episode_title: "A Son for a Son".into(),
            season_number: 2,
            episode_number: 1,
            air_date: "2024-06-16".into(),
            air_time: "21:00".into(),
            provider_id: "itvx".into(),
            provider_name: "ITVX".into(),
            is_free_to_air: true,
            deep_link: Some("https://www.itv.com/watch/hotd".into()),
            poster_url: Some("https://images.tvmaze.com/hotd.jpg".into()),
            description: None,
            network_name: None,
            show_id: None,
        },
        ScheduleItem {
            id: "sched_3".into(),
            show_title: "Bridgerton".into(),
            episode_title: "Out of the Shadows".into(),
            season_number: 3,
            episode_number: 1,
            air_date: "2024-05-16".into(),
            air_time: "08:00".into(),
            provider_id: "channel4".into(),
            provider_name: "Channel 4".into(),
            is_free_to_air: true,
            deep_link: Some("https://www.channel4.com/programmes/123".into()),
            poster_url: Some("https://images.tvmaze.com/bridgerton.jpg".into()),
            description: None,
            network_name: None,
            show_id: None,
        },
    ];

    engine
        .insert_schedule_items(&items)
        .await
        .expect("Failed to insert schedule items");

    let schedule = engine
        .get_filtered_schedule()
        .await
        .expect("Failed to get filtered schedule");
    assert_eq!(schedule.len(), 3);
    assert_eq!(schedule[0].provider_id, "bbc_iplayer");
    assert!(schedule[0].is_free_to_air);

    // Disable channel4
    let enabled = vec!["bbc_iplayer".to_string(), "itvx".to_string()];
    engine
        .update_subscriptions(&enabled)
        .await
        .expect("Failed to update subscriptions");

    let filtered = engine
        .get_filtered_schedule()
        .await
        .expect("Failed to get filtered schedule");
    assert_eq!(filtered.len(), 2);
    assert!(!filtered.iter().any(|item| item.provider_id == "channel4"));
    assert_eq!(filtered[0].provider_id, "bbc_iplayer");
    assert_eq!(filtered[1].provider_id, "itvx");
}

#[tokio::test]
async fn test_mock_schedule_store_filtering_and_ordering() {
    let mock = MockScheduleStore::new();
    let items = vec![
        ScheduleItem {
            id: "s1".into(),
            show_title: "Show A".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2024-06-01".into(),
            air_time: "20:00".into(),
            provider_id: "sky_tv".into(),
            provider_name: "Sky TV".into(),
            is_free_to_air: false,
            deep_link: None,
            poster_url: None,
            description: None,
            network_name: None,
            show_id: None,
        },
        ScheduleItem {
            id: "s2".into(),
            show_title: "Show B".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2024-06-01".into(),
            air_time: "21:00".into(),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            is_free_to_air: true,
            deep_link: None,
            poster_url: None,
            description: None,
            network_name: None,
            show_id: None,
        },
    ];

    mock.insert_schedule_items(&items).await.unwrap();
    let retrieved = mock.get_filtered_schedule().await.unwrap();
    assert_eq!(retrieved.len(), 2);
    assert_eq!(retrieved[0].id, "s2");
}

#[tokio::test]
async fn test_insert_schedule_items_rejects_unknown_provider_atomically() {
    let temp_dir = tempfile::tempdir().unwrap();
    let engine = SqliteEngine::new(temp_dir.path().join("test_atomic.db"));
    engine.initialize().await.unwrap();

    let item = |id: &str, provider_id: &str| ScheduleItem {
        id: id.into(),
        show_title: "Show".into(),
        episode_title: "Ep".into(),
        season_number: 1,
        episode_number: 1,
        air_date: "2024-05-11".into(),
        air_time: "19:00".into(),
        provider_id: provider_id.into(),
        provider_name: "N/A".into(),
        is_free_to_air: false,
        deep_link: None,
        poster_url: None,
        description: None,
        network_name: None,
        show_id: None,
    };

    let result = engine
        .insert_schedule_items(&[item("ok_1", "bbc_iplayer"), item("bad_1", "ghost_provider")])
        .await;
    let error = result.expect_err("unknown provider must be rejected");
    assert!(error.to_string().contains("ghost_provider"));

    let schedule = engine.get_filtered_schedule().await.unwrap();
    assert!(
        schedule.iter().all(|i| i.id != "ok_1"),
        "valid item in the same batch must not persist"
    );
}

#[tokio::test]
async fn test_uninitialized_sqlite_engine_schedule_methods_return_connection_failed() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("uninit_sched.db");
    let engine = SqliteEngine::new(&db_path);

    match engine.get_filtered_schedule().await {
        Err(shared::models::EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }

    match engine.insert_schedule_items(&[]).await {
        Err(shared::models::EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }
}

#[tokio::test]
async fn test_schedule_store_database_error_when_tables_dropped() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("dropped_sched.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query("DROP TABLE schedule_items")
        .execute(&pool)
        .await
        .unwrap();

    match engine.get_filtered_schedule().await {
        Err(shared::models::EngineError::DatabaseError(msg)) => {
            assert!(msg.contains("no such table"));
        }
        other => panic!("Expected DatabaseError, got {:?}", other),
    }
}

#[tokio::test]
async fn test_insert_schedule_items_disambiguates_homonym_by_provider_watchlist_and_year() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("homonym_sched.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT INTO shows (id, title, original_title, release_year, provider_ids, popularity) VALUES \
         ('81791', 'The Day', 'De Dag', 2018, '[\"channel4\"]', 25.0), \
         ('339650', 'The Day', 'The Day', 2026, '[\"paramount_plus\"]', 40.0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO watchlist (show_id) VALUES ('339650')")
        .execute(&pool)
        .await
        .unwrap();

    engine
        .insert_schedule_items(&[ScheduleItem {
            id: "tvmaze_3824358".into(),
            show_title: "The Day".into(),
            episode_title: "Episode 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-12-31".into(),
            air_time: "00:01".into(),
            provider_id: "paramount_plus".into(),
            provider_name: "Paramount+".into(),
            is_free_to_air: false,
            deep_link: None,
            poster_url: None,
            description: None,
            network_name: Some("Paramount+".into()),
            show_id: None,
        }])
        .await
        .expect("insert schedule item");

    let (linked_id,): (Option<String>,) =
        sqlx::query_as("SELECT show_id FROM schedule_items WHERE id = 'tvmaze_3824358'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(linked_id.as_deref(), Some("339650"));
}
