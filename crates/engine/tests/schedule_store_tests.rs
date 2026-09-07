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
        },
        ScheduleItem {
            id: "sched_2".into(),
            show_title: "House of the Dragon".into(),
            episode_title: "A Son for a Son".into(),
            season_number: 2,
            episode_number: 1,
            air_date: "2024-06-16".into(),
            air_time: "21:00".into(),
            provider_id: "sky_tv".into(),
            provider_name: "Sky TV".into(),
            is_free_to_air: false,
            deep_link: Some("https://www.sky.com/watch/hotd".into()),
            poster_url: Some("https://images.tvmaze.com/hotd.jpg".into()),
            description: None,
        },
        ScheduleItem {
            id: "sched_3".into(),
            show_title: "Bridgerton".into(),
            episode_title: "Out of the Shadows".into(),
            season_number: 3,
            episode_number: 1,
            air_date: "2024-05-16".into(),
            air_time: "08:00".into(),
            provider_id: "netflix_uk".into(),
            provider_name: "Netflix UK".into(),
            is_free_to_air: false,
            deep_link: Some("https://www.netflix.com/title/123".into()),
            poster_url: Some("https://images.tvmaze.com/bridgerton.jpg".into()),
            description: None,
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

    // Disable netflix_uk
    let enabled = vec!["bbc_iplayer".to_string(), "sky_tv".to_string()];
    engine
        .update_subscriptions(&enabled)
        .await
        .expect("Failed to update subscriptions");

    let filtered = engine
        .get_filtered_schedule()
        .await
        .expect("Failed to get filtered schedule");
    assert_eq!(filtered.len(), 2);
    assert!(!filtered.iter().any(|item| item.provider_id == "netflix_uk"));
    assert_eq!(filtered[0].provider_id, "bbc_iplayer");
    assert_eq!(filtered[1].provider_id, "sky_tv");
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
        },
    ];

    mock.insert_schedule_items(&items).await.unwrap();
    let retrieved = mock.get_filtered_schedule().await.unwrap();
    assert_eq!(retrieved.len(), 2);
    assert_eq!(retrieved[0].id, "s2");
}
