use axum::{routing::get, Json, Router};
use engine::traits::{CatalogStore, ExternalProviderSource, ScheduleProvider, SubscriptionStore};
use engine::tvmaze::{MockScheduleProvider, TvMazeClient};
use engine::{MockCatalogStore, MockSubscriptionStore};
use shared::models::{ScheduleItem, ShowSearchResult};
use std::net::SocketAddr;
use std::sync::Arc;

mod when_fetching_and_mapping_uk_schedule {
    use super::*;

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
                    "officialSite": "https://www.bbc.co.uk/programmes/b006q2x0",
                    "externals": {
                        "imdb": "tt0436992"
                    }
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
                    "officialSite": null,
                    "externals": {
                        "imdb": null
                    }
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

        let catalog_store = Arc::new(MockCatalogStore::new());
        catalog_store
            .upsert_shows(&[ShowSearchResult {
                id: "tmdb_show_doc_who".into(),
                title: "Doctor Who".into(),
                release_year: Some(2005),
                overview: Some("Doctor Who overview".into()),
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: Some(100.0),
                imdb_id: Some("tt0436992".into()),
                tvdb_id: None,
            }])
            .await
            .unwrap();

        let client = TvMazeClient::new()
            .with_base_url(format!("http://{addr}"))
            .with_catalog_store(catalog_store);
        let store = MockSubscriptionStore::new();
        let providers = store.get_all_providers("GB").await.unwrap();
        let items = client
            .fetch_schedule("GB", &providers, &store)
            .await
            .expect("Failed to fetch schedule");

        server.abort();

        assert_eq!(items.len(), 2);

        let doc_who = items.iter().find(|i| i.show_title == "Doctor Who").unwrap();
        assert_eq!(doc_who.provider_id, "bbc_iplayer");
        assert_eq!(doc_who.provider_name, "BBC iPlayer");
        assert!(doc_who.is_free_to_air);
        assert_eq!(doc_who.network_name.as_deref(), Some("BBC One"));
        assert_eq!(doc_who.show_id.as_deref(), Some("tmdb_show_doc_who"));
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
        let registered = store
            .find_provider_by_external_id(ExternalProviderSource::TvMaze, "20")
            .await
            .unwrap()
            .expect("unmapped network 20 must be registered dynamically");
        assert_eq!(hotd.provider_id, registered);
        assert_eq!(hotd.provider_id, "sky_tv");
        assert_eq!(hotd.provider_name, "Sky TV");
        assert_eq!(hotd.network_name.as_deref(), Some("Sky Atlantic"));
        assert_eq!(hotd.show_id, None);
        assert!(!hotd.is_free_to_air);
    }
}

mod when_using_mock_schedule_provider {
    use super::*;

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
            network_name: None,
            show_id: None,
        }];
        mock.set_items(sample.clone()).await;

        let store = MockSubscriptionStore::new();
        let items = mock.fetch_schedule("GB", &[], &store).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].show_title, "Mock Show");

        mock.set_failure(true).await;
        assert!(mock.fetch_schedule("GB", &[], &store).await.is_err());
    }
}

mod when_mapping_networks_to_uk_providers {
    use engine::tvmaze::client::map_network_to_uk_provider;

    #[test]
    fn test_map_network_to_uk_provider_all_variants() {
        assert_eq!(
            map_network_to_uk_provider("BBC One"),
            Some(("bbc_iplayer", "BBC iPlayer", true))
        );
        assert_eq!(
            map_network_to_uk_provider("CBBC"),
            Some(("bbc_iplayer", "BBC iPlayer", true))
        );
        assert_eq!(
            map_network_to_uk_provider("CBeebies"),
            Some(("bbc_iplayer", "BBC iPlayer", true))
        );
        assert_eq!(
            map_network_to_uk_provider("ITV1"),
            Some(("itvx", "ITVX", true))
        );
        assert_eq!(
            map_network_to_uk_provider("STV"),
            Some(("itvx", "ITVX", true))
        );
        assert_eq!(
            map_network_to_uk_provider("Channel 4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("Channel4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("E4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("More4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("Film4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("National Geographic Wild"),
            Some(("disney_plus_uk", "Disney+ UK", false))
        );
        assert_eq!(
            engine::pure::ProviderNormalizer::normalize("National Geographic Wild").map(|c| c.slug),
            Some("disney_plus_uk".to_string())
        );
        assert_eq!(
            map_network_to_uk_provider("4seven"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("Sky Atlantic"),
            Some(("sky_tv", "Sky TV", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Netflix UK"),
            Some(("netflix_uk", "Netflix UK", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Disney+ UK"),
            Some(("disney_plus_uk", "Disney+ UK", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Apple TV+"),
            Some(("apple_tv_plus", "Apple TV+", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Amazon Prime"),
            Some(("prime_video_uk", "Prime Video UK", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Prime Video"),
            Some(("prime_video_uk", "Prime Video UK", false))
        );
        assert_eq!(
            map_network_to_uk_provider("NOW"),
            Some(("now_tv", "NOW", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Paramount+"),
            Some(("paramount_plus", "Paramount+", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Paramount Network"),
            Some(("paramount_plus", "Paramount+", false))
        );
        assert_eq!(map_network_to_uk_provider("Syfy Channel"), None);
    }
}

async fn spawn_schedule_server(
    payload: serde_json::Value,
) -> (String, tokio::task::JoinHandle<()>) {
    let app = Router::new().route(
        "/schedule",
        get(move || {
            let p = payload.clone();
            async move { Json(p) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), handle)
}

fn episode(
    id: i64,
    network: serde_json::Value,
    web_channel: serde_json::Value,
) -> serde_json::Value {
    serde_json::json!({
        "id": id, "url": null, "name": "Ep", "season": 1, "number": 1,
        "airdate": "2024-05-11", "airtime": "19:00",
        "show": {
            "id": 900 + id, "url": null, "name": format!("Show {id}"), "image": null,
            "network": network, "webChannel": web_channel, "officialSite": null
        }
    })
}

mod when_registering_unseen_networks {
    use super::*;

    #[tokio::test]
    async fn test_tvmaze_client_keeps_every_episode_and_registers_each_unseen_network_once() {
        let null = serde_json::Value::Null;
        let payload = serde_json::json!([
            episode(
                1,
                serde_json::json!({"id": 12, "name": "BBC One"}),
                null.clone()
            ),
            episode(
                2,
                serde_json::json!({"id": 777, "name": "Quirky TV"}),
                null.clone()
            ),
            episode(
                3,
                serde_json::json!({"id": 777, "name": "Quirky TV"}),
                null.clone()
            ),
            episode(
                4,
                null.clone(),
                serde_json::json!({"id": 888, "name": "Web Thing"})
            ),
            episode(5, serde_json::json!({"name": "No Id Net"}), null.clone()),
            episode(6, null.clone(), null.clone()),
        ]);
        let (base, server) = spawn_schedule_server(payload).await;
        let client = TvMazeClient::new().with_base_url(base);
        let store = MockSubscriptionStore::new();
        let providers = store.get_all_providers("GB").await.unwrap();

        let items = client
            .fetch_schedule("GB", &providers, &store)
            .await
            .unwrap();
        server.abort();

        assert_eq!(
            items.len(),
            5,
            "only the episode with no network at all is skipped"
        );
        assert_eq!(items[0].provider_id, "bbc_iplayer");
        assert_eq!(items[0].network_name.as_deref(), Some("BBC One"));
        assert!(items[0].is_free_to_air);
        assert_eq!(items[1].provider_id, items[2].provider_id);
        assert_ne!(items[1].provider_id, "bbc_iplayer");
        assert_eq!(items[1].provider_name, "Quirky TV");
        assert_eq!(items[1].network_name.as_deref(), Some("Quirky TV"));
        assert!(!items[1].is_free_to_air);
        assert_eq!(items[3].provider_name, "Web Thing");
        assert_eq!(items[3].network_name.as_deref(), Some("Web Thing"));
        assert_eq!(items[4].provider_name, "No Id Net");
        assert_eq!(items[4].network_name.as_deref(), Some("No Id Net"));

        let all = store.get_all_providers("GB").await.unwrap();
        assert_eq!(all.iter().filter(|p| p.name == "Quirky TV").count(), 1);
    }
}

mod when_requesting_dynamic_region {
    use super::*;
    use axum::extract::Query;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[tokio::test]
    async fn test_tvmaze_client_requests_dynamic_region() {
        let seen = Arc::new(Mutex::new(None));
        let seen_handler = seen.clone();
        let app = Router::new().route(
            "/schedule",
            get(move |Query(q): Query<HashMap<String, String>>| {
                let seen = seen_handler.clone();
                async move {
                    *seen.lock().unwrap() = q.get("country").cloned();
                    Json(serde_json::json!([]))
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let client = TvMazeClient::new().with_base_url(format!("http://{addr}"));
        let store = MockSubscriptionStore::new();
        client.fetch_schedule("US", &[], &store).await.unwrap();
        server.abort();
        assert_eq!(seen.lock().unwrap().as_deref(), Some("US"));
    }
}

mod when_handling_tvmaze_api_errors_and_edge_cases {
    use super::*;
    use axum::http::StatusCode;

    #[tokio::test]
    async fn test_tvmaze_client_errors_and_edge_cases() {
        // 1. 500 error from API
        let app = Router::new().route(
            "/schedule",
            get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let client = TvMazeClient::new().with_base_url(format!("http://{addr}"));
        let store = MockSubscriptionStore::new();
        let err = client.fetch_schedule("GB", &[], &store).await.unwrap_err();
        assert!(err.to_string().contains("500"));
        server.abort();

        // 2. Connection failure
        let client_bad = TvMazeClient::new().with_base_url("http://127.0.0.1:1");
        let err_conn = client_bad
            .fetch_schedule("GB", &[], &store)
            .await
            .unwrap_err();
        assert!(err_conn.to_string().contains("TVMaze request failed"));

        // 3. Edge cases in parsing:
        // - Episode without show: skipped
        // - Network with ID only (name null): falls back to "TVMaze network 555"
        // - Network with both id and name null: skipped
        let payload = serde_json::json!([
            {
                "id": 1,
                "airdate": "2024-05-11",
                "airtime": "19:00",
                "show": null
            },
            {
                "id": 2,
                "airdate": "2024-05-11",
                "airtime": "19:00",
                "show": {
                    "id": 99,
                    "name": "Nameless Net Show",
                    "network": { "id": 555, "name": null },
                    "webChannel": null
                }
            },
            {
                "id": 3,
                "airdate": "2024-05-11",
                "airtime": "19:00",
                "show": {
                    "id": 100,
                    "name": "Ghost Net Show",
                    "network": { "id": null, "name": null },
                    "webChannel": null
                }
            }
        ]);
        let (base, server) = spawn_schedule_server(payload).await;
        let client = TvMazeClient::new().with_base_url(base);
        let items = client.fetch_schedule("GB", &[], &store).await.unwrap();
        server.abort();

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].show_title, "Nameless Net Show");
        assert_eq!(items[0].provider_name, "TVMaze network 555");
    }
}

mod when_linking_imdb_ids_and_preserving_linear_networks {
    use super::*;

    #[tokio::test]
    async fn test_tvmaze_client_imdb_linkage_and_network_name_bdd() {
        let payload = serde_json::json!([
            {
                "id": 201,
                "airdate": "2024-05-11",
                "airtime": "19:00",
                "show": {
                    "id": 801,
                    "name": "Doctor Who",
                    "network": { "id": 12, "name": "BBC One" },
                    "webChannel": null,
                    "externals": { "imdb": "tt0436992" }
                }
            },
            {
                "id": 202,
                "airdate": "2024-05-11",
                "airtime": "20:00",
                "show": {
                    "id": 802,
                    "name": "Unmatched Mystery",
                    "network": { "id": 12, "name": "BBC One" },
                    "webChannel": null,
                    "externals": { "imdb": "tt9999999" }
                }
            },
            {
                "id": 203,
                "airdate": "2024-05-11",
                "airtime": "21:00",
                "show": {
                    "id": 803,
                    "name": "Null IMDb Show",
                    "network": { "id": 20, "name": "Sky Atlantic" },
                    "webChannel": null,
                    "externals": { "imdb": null }
                }
            }
        ]);

        let (base, server) = spawn_schedule_server(payload).await;

        let catalog_store = Arc::new(MockCatalogStore::new());
        catalog_store
            .upsert_shows(&[ShowSearchResult {
                id: "show_tmdb_doctor_who".into(),
                title: "Doctor Who".into(),
                release_year: Some(2005),
                overview: None,
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: Some(100.0),
                imdb_id: Some("tt0436992".into()),
                tvdb_id: None,
            }])
            .await
            .unwrap();

        let client = TvMazeClient::new()
            .with_base_url(base.clone())
            .with_catalog_store(catalog_store);

        let store = MockSubscriptionStore::new();
        let providers = store.get_all_providers("GB").await.unwrap();
        let items = client
            .fetch_schedule("GB", &providers, &store)
            .await
            .unwrap();

        // 1. Linked show: Doctor Who links to local TMDB show_id via IMDb
        let dw = items.iter().find(|i| i.show_title == "Doctor Who").unwrap();
        assert_eq!(dw.show_id.as_deref(), Some("show_tmdb_doctor_who"));
        assert_eq!(dw.network_name.as_deref(), Some("BBC One"));

        // 2. Unmatched IMDb returns None
        let unmatched = items
            .iter()
            .find(|i| i.show_title == "Unmatched Mystery")
            .unwrap();
        assert_eq!(unmatched.show_id, None);
        assert_eq!(unmatched.network_name.as_deref(), Some("BBC One"));

        // 3. Null IMDb returns None
        let null_imdb = items
            .iter()
            .find(|i| i.show_title == "Null IMDb Show")
            .unwrap();
        assert_eq!(null_imdb.show_id, None);
        assert_eq!(null_imdb.network_name.as_deref(), Some("Sky Atlantic"));

        // 4. Client without catalog_store does not link
        let client_no_store = TvMazeClient::new().with_base_url(base);
        let items_no_store = client_no_store
            .fetch_schedule("GB", &providers, &store)
            .await
            .unwrap();
        assert_eq!(items_no_store[0].show_id, None);

        server.abort();
    }

    #[tokio::test]
    async fn test_multiday_linear_and_filtered_web_schedule_sync() {
        use axum::extract::Query;
        use std::collections::HashMap;
        use std::sync::Mutex;

        let linear_dates = Arc::new(Mutex::new(Vec::<String>::new()));
        let web_dates = Arc::new(Mutex::new(Vec::<String>::new()));
        let linear_dates_h = linear_dates.clone();
        let web_dates_h = web_dates.clone();

        let app = Router::new()
            .route(
                "/schedule",
                get(move |Query(q): Query<HashMap<String, String>>| {
                    let dates = linear_dates_h.clone();
                    async move {
                        let date = q.get("date").cloned().unwrap_or_default();
                        let mut guard = dates.lock().unwrap();
                        let idx = guard.len();
                        guard.push(date.clone());
                        if idx == 0 {
                            Json(serde_json::json!([
                                {
                                    "id": 9001,
                                    "name": "Linear Day 0",
                                    "season": 1,
                                    "number": 1,
                                    "airdate": date,
                                    "airtime": "21:00",
                                    "show": {
                                        "id": 1,
                                        "name": "BBC Show",
                                        "network": { "id": 12, "name": "BBC One" },
                                        "webChannel": null
                                    }
                                }
                            ]))
                        } else {
                            // Duplicate 9001 + new 9002 on day 1+
                            Json(serde_json::json!([
                                {
                                    "id": 9001,
                                    "name": "Linear Day 0",
                                    "season": 1,
                                    "number": 1,
                                    "airdate": date,
                                    "airtime": "21:00",
                                    "show": {
                                        "id": 1,
                                        "name": "BBC Show",
                                        "network": { "id": 12, "name": "BBC One" },
                                        "webChannel": null
                                    }
                                },
                                {
                                    "id": 9002,
                                    "name": "Linear Future",
                                    "season": 2,
                                    "number": 1,
                                    "airdate": date,
                                    "airtime": "20:00",
                                    "show": {
                                        "id": 2,
                                        "name": "ITV Drama",
                                        "network": { "id": 35, "name": "ITV1" },
                                        "webChannel": null
                                    }
                                }
                            ]))
                        }
                    }
                }),
            )
            .route(
                "/schedule/web",
                get(move |Query(q): Query<HashMap<String, String>>| {
                    let dates = web_dates_h.clone();
                    async move {
                        let date = q.get("date").cloned().unwrap_or_default();
                        let mut guard = dates.lock().unwrap();
                        let idx = guard.len();
                        guard.push(date.clone());
                        if idx == 0 {
                            Json(serde_json::json!([
                                {
                                    "id": 9101,
                                    "name": "iPlayer Drop",
                                    "season": 1,
                                    "number": 1,
                                    "airdate": date,
                                    "airtime": "06:00",
                                    "_embedded": {
                                        "show": {
                                            "id": 10,
                                            "name": "Midwife Prequel",
                                            "network": null,
                                            "webChannel": { "id": 26, "name": "BBC iPlayer", "country": { "code": "GB" } },
                                            "externals": { "imdb": null }
                                        }
                                    }
                                },
                                {
                                    "id": 9102,
                                    "name": "Philosopher's Stone",
                                    "season": 1,
                                    "number": 1,
                                    "airdate": date,
                                    "airtime": "08:00",
                                    "_embedded": {
                                        "show": {
                                            "id": 11,
                                            "name": "Harry Potter",
                                            "network": null,
                                            "webChannel": { "id": 329, "name": "HBO Max", "country": null },
                                            "externals": { "imdb": "tt13918446" }
                                        }
                                    }
                                },
                                {
                                    "id": 9103,
                                    "name": "Chinese Drama",
                                    "season": 1,
                                    "number": 1,
                                    "airdate": date,
                                    "airtime": "12:00",
                                    "_embedded": {
                                        "show": {
                                            "id": 12,
                                            "name": "Tencent Show",
                                            "network": null,
                                            "webChannel": { "id": 104, "name": "Tencent QQ", "country": { "code": "CN" } },
                                            "externals": { "imdb": null }
                                        }
                                    }
                                },
                                {
                                    "id": 9104,
                                    "name": "Global Non-SVOD",
                                    "season": 1,
                                    "number": 1,
                                    "airdate": date,
                                    "airtime": "12:00",
                                    "_embedded": {
                                        "show": {
                                            "id": 13,
                                            "name": "iQIYI Show",
                                            "network": null,
                                            "webChannel": { "id": 407, "name": "iQIYI", "country": null },
                                            "externals": { "imdb": null }
                                        }
                                    }
                                }
                            ]))
                        } else {
                            Json(serde_json::json!([]))
                        }
                    }
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let catalog_store = Arc::new(MockCatalogStore::new());
        catalog_store
            .upsert_shows(&[ShowSearchResult {
                id: "224377".into(),
                title: "Harry Potter".into(),
                release_year: Some(2026),
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: Some(100.0),
                imdb_id: Some("tt13918446".into()),
                tvdb_id: None,
            }])
            .await
            .unwrap();

        let client = TvMazeClient::new()
            .with_base_url(format!("http://{addr}"))
            .with_catalog_store(catalog_store)
            .with_lookahead_days(3)
            .with_web_schedule(true);

        let store = MockSubscriptionStore::new();
        let providers = store.get_all_providers("GB").await.unwrap();
        let items = client
            .fetch_schedule("GB", &providers, &store)
            .await
            .unwrap();
        server.abort();

        assert_eq!(linear_dates.lock().unwrap().len(), 3);
        assert_eq!(web_dates.lock().unwrap().len(), 3);

        // Deduplicated linear (9001 + 9002) + filtered web (9101 BBC iPlayer + 9102 HBO Max)
        assert_eq!(items.len(), 4);
        assert!(items.iter().any(|i| i.id == "tvmaze_9001"));
        assert!(items.iter().any(|i| i.id == "tvmaze_9002"));
        assert!(items
            .iter()
            .any(|i| i.id == "tvmaze_9101" && i.provider_id == "bbc_iplayer"));

        let hp = items
            .iter()
            .find(|i| i.id == "tvmaze_9102")
            .expect("Harry Potter on HBO Max must be included");
        assert_eq!(hp.show_id.as_deref(), Some("224377"));
        assert_eq!(hp.provider_id, "hbo_max");

        assert!(!items.iter().any(|i| i.show_title == "Tencent Show"));
        assert!(!items.iter().any(|i| i.show_title == "iQIYI Show"));

        let all_providers = store.get_all_providers("GB").await.unwrap();
        assert!(!all_providers.iter().any(|p| p.name == "Tencent QQ"));
        assert!(!all_providers.iter().any(|p| p.name == "iQIYI"));
    }

    #[tokio::test]
    async fn test_tvmaze_specials_skipped_or_stored_as_season_zero() {
        let payload = serde_json::json!([
            {
                "id": 3868383,
                "name": "The Secret Genius of The Traitors",
                "season": 5,
                "number": null,
                "type": "insignificant_special",
                "airdate": "2026-12-30",
                "airtime": "20:00",
                "show": {
                    "id": 58174,
                    "name": "The Traitors",
                    "network": { "id": 12, "name": "BBC One" },
                    "webChannel": null
                }
            },
            {
                "id": 3868384,
                "name": "The Great Festive Bake Off",
                "season": 17,
                "number": null,
                "type": "significant_special",
                "airdate": "2026-12-25",
                "airtime": "20:00",
                "show": {
                    "id": 1001,
                    "name": "The Great British Bake Off",
                    "network": { "id": 45, "name": "Channel 4" },
                    "webChannel": null
                }
            },
            {
                "id": 3838770,
                "name": "Episode 1",
                "season": 5,
                "number": 1,
                "type": "regular",
                "airdate": "2027-01-01",
                "airtime": "20:00",
                "show": {
                    "id": 58174,
                    "name": "The Traitors",
                    "network": { "id": 12, "name": "BBC One" },
                    "webChannel": null
                }
            }
        ]);

        let (base, server) = spawn_schedule_server(payload).await;
        let client = TvMazeClient::new().with_base_url(base);
        let store = MockSubscriptionStore::new();
        let providers = store.get_all_providers("GB").await.unwrap();
        let items = client
            .fetch_schedule("GB", &providers, &store)
            .await
            .unwrap();
        server.abort();

        assert!(
            !items.iter().any(|i| i.id == "tvmaze_3868383"),
            "insignificant_special must be skipped"
        );

        let bake_off = items
            .iter()
            .find(|i| i.id == "tvmaze_3868384")
            .expect("significant_special must be included");
        assert_eq!(bake_off.season_number, 0);
        assert_eq!(bake_off.episode_number, 0);
        assert_eq!(bake_off.air_date, "2026-12-25");

        let traitors = items
            .iter()
            .find(|i| i.id == "tvmaze_3838770")
            .expect("regular episode must be included");
        assert_eq!(traitors.season_number, 5);
        assert_eq!(traitors.episode_number, 1);
        assert_eq!(traitors.air_date, "2027-01-01");
    }
}
