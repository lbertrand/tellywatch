use axum::{routing::get, Json, Router};
use engine::traits::ScheduleProvider;
use engine::tvmaze::{MockScheduleProvider, TvMazeClient};
use shared::models::ScheduleItem;
use std::net::SocketAddr;

#[tokio::test]
async fn test_tvmaze_client_fetches_and_maps_uk_schedule() {
    let mock_payload = serde_json::json!([
        {
            "id": 101,
            "url": "https://www.tvmaze.com/episodes/101/space-babies",
            "name": "Space Babies",
            "season": 14,
            "number": 1,
            "airdate": "2024-05-11",
            "airtime": "19:00",
            "image": null,
            "show": {
                "id": 501,
                "url": "https://www.tvmaze.com/shows/501/doctor-who",
                "name": "Doctor Who",
                "image": {
                    "medium": "https://static.tvmaze.com/doctor_who_medium.jpg",
                    "original": "https://static.tvmaze.com/doctor_who_orig.jpg"
                },
                "network": {
                    "id": 12,
                    "name": "BBC One",
                    "country": { "name": "United Kingdom", "code": "GB" }
                },
                "webChannel": null,
                "officialSite": "https://www.bbc.co.uk/programmes/b006q2x0"
            }
        },
        {
            "id": 102,
            "url": "https://www.tvmaze.com/episodes/102/hotd",
            "name": "A Son for a Son",
            "season": 2,
            "number": 1,
            "airdate": "2024-06-16",
            "airtime": "21:00",
            "image": null,
            "show": {
                "id": 502,
                "url": "https://www.tvmaze.com/shows/502/house-of-the-dragon",
                "name": "House of the Dragon",
                "image": {
                    "medium": "https://static.tvmaze.com/hotd_medium.jpg"
                },
                "network": {
                    "id": 20,
                    "name": "Sky Atlantic",
                    "country": { "name": "United Kingdom", "code": "GB" }
                },
                "webChannel": null,
                "officialSite": null
            }
        }
    ]);

    let app = Router::new().route(
        "/schedule",
        get(move || {
            let p = mock_payload.clone();
            async move { Json(p) }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = TvMazeClient::new().with_base_url(format!("http://{addr}"));
    let items = client
        .fetch_uk_schedule()
        .await
        .expect("Failed to fetch schedule");

    server.abort();

    assert_eq!(items.len(), 2);

    let doc_who = items.iter().find(|i| i.show_title == "Doctor Who").unwrap();
    assert_eq!(doc_who.provider_id, "bbc_iplayer");
    assert_eq!(doc_who.provider_name, "BBC iPlayer");
    assert!(doc_who.is_free_to_air);
    assert_eq!(
        doc_who.deep_link.as_deref(),
        Some("https://www.bbc.co.uk/programmes/b006q2x0")
    );
    assert_eq!(
        doc_who.poster_url.as_deref(),
        Some("https://static.tvmaze.com/doctor_who_medium.jpg")
    );

    let hotd = items
        .iter()
        .find(|i| i.show_title == "House of the Dragon")
        .unwrap();
    assert_eq!(hotd.provider_id, "sky_tv");
    assert_eq!(hotd.provider_name, "Sky TV");
    assert!(!hotd.is_free_to_air);
}

#[tokio::test]
async fn test_mock_schedule_provider() {
    let mock = MockScheduleProvider::new();
    let sample = vec![ScheduleItem {
        id: "mock_1".into(),
        show_title: "Mock Show".into(),
        episode_title: "Pilot".into(),
        season_number: 1,
        episode_number: 1,
        air_date: "2024-01-01".into(),
        air_time: "20:00".into(),
        provider_id: "channel4".into(),
        provider_name: "Channel 4".into(),
        is_free_to_air: true,
        deep_link: None,
        poster_url: None,
        description: None,
    }];
    mock.set_items(sample.clone()).await;

    let items = mock.fetch_uk_schedule().await.unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].show_title, "Mock Show");

    mock.set_failure(true).await;
    assert!(mock.fetch_uk_schedule().await.is_err());
}

#[test]
fn test_map_network_to_uk_provider_paramount_plus() {
    use engine::tvmaze::client::map_network_to_uk_provider;
    assert_eq!(
        map_network_to_uk_provider("Paramount+"),
        Some(("paramount_plus", "Paramount+", false))
    );
    assert_eq!(
        map_network_to_uk_provider("Paramount Network"),
        Some(("paramount_plus", "Paramount+", false))
    );
}
