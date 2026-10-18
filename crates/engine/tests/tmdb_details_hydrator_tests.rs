use axum::extract::{Path, Query};
use axum::routing::get;
use axum::{Json, Router};
use engine::tmdb::details::{RichHydrationOutcome, TmdbRichHydrator, MAX_APPENDED_SEASONS};
use std::collections::HashMap;
use std::net::SocketAddr;

async fn spawn_mock_server(app: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), handle)
}

mod when_hydrating_unified_show_detail {
    use super::*;

    mod given_show_with_25_seasons {
        use super::*;

        #[tokio::test]
        async fn it_clamps_appended_seasons_to_15_in_request_and_response() {
            let captured_append = std::sync::Arc::new(tokio::sync::Mutex::new(String::new()));
            let captured_clone = captured_append.clone();

            let app = Router::new().route(
                "/3/tv/{id}",
                get(
                    move |Path(id): Path<String>, Query(params): Query<HashMap<String, String>>| {
                        let cap = captured_clone.clone();
                        async move {
                            assert_eq!(id, "456");
                            let append = params
                                .get("append_to_response")
                                .cloned()
                                .unwrap_or_default();
                            *cap.lock().await = append;

                            let mut body = serde_json::json!({
                                "id": 456,
                                "name": "The Simpsons",
                                "first_air_date": "1989-12-17",
                                "overview": "Animated sitcom.",
                                "number_of_seasons": 25,
                                "seasons": (1..=25).map(|n| serde_json::json!({
                                    "season_number": n,
                                    "episode_count": 1,
                                    "name": format!("Season {n}")
                                })).collect::<Vec<_>>()
                            });

                            if let Some(obj) = body.as_object_mut() {
                                for n in 1..=25 {
                                    obj.insert(
                                        format!("season/{n}"),
                                        serde_json::json!({
                                            "episodes": [
                                                {
                                                    "episode_number": 1,
                                                    "name": format!("S{n}E1"),
                                                    "air_date": "2020-01-01",
                                                    "overview": format!("Overview {n}")
                                                }
                                            ]
                                        }),
                                    );
                                }
                            }

                            Json(body)
                        }
                    },
                ),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let hydrator = TmdbRichHydrator::new()
                .with_base_url(base_url)
                .with_season_count(25);

            let outcome = hydrator
                .fetch_unified_show_detail("456")
                .await
                .expect("Expected 25-season show hydration to succeed");
            server.abort();

            let append_param = captured_append.lock().await.clone();
            let parts: Vec<&str> = append_param.split(',').collect();
            let season_parts: Vec<&&str> =
                parts.iter().filter(|p| p.starts_with("season/")).collect();

            assert_eq!(season_parts.len(), MAX_APPENDED_SEASONS);
            assert!(parts.contains(&"season/1"));
            assert!(parts.contains(&"season/15"));
            assert!(!parts.contains(&"season/16"));
            assert!(!parts.contains(&"season/25"));

            match outcome {
                RichHydrationOutcome::Hydrated(payload) => {
                    assert_eq!(payload.id, "456");
                    assert_eq!(payload.title, "The Simpsons");
                    assert_eq!(payload.seasons.len(), 15);
                    assert_eq!(payload.episodes.len(), 15);
                    assert!(payload.episodes.iter().all(|ep| ep.season_number <= 15));
                }
                other => panic!("Expected Hydrated outcome, got {other:?}"),
            }
        }
    }

    mod given_non_existent_show_returning_http_404 {
        use super::*;
        use axum::http::StatusCode;
        use axum::response::IntoResponse;
        use std::sync::atomic::{AtomicUsize, Ordering};

        #[tokio::test]
        async fn it_returns_unavailable_status_without_retry_loops() {
            let request_count = std::sync::Arc::new(AtomicUsize::new(0));
            let count_clone = request_count.clone();

            let app = Router::new().route(
                "/3/tv/{id}",
                get(move |Path(id): Path<String>| {
                    let counter = count_clone.clone();
                    async move {
                        assert_eq!(id, "999999");
                        counter.fetch_add(1, Ordering::SeqCst);
                        (
                            StatusCode::NOT_FOUND,
                            r#"{"status_code":34,"status_message":"The resource you requested could not be found."}"#,
                        )
                            .into_response()
                    }
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let hydrator = TmdbRichHydrator::new().with_base_url(base_url);

            let outcome = hydrator
                .fetch_unified_show_detail("999999")
                .await
                .expect("Expected 404 Not Found to return Ok(Unavailable)");
            server.abort();

            assert_eq!(
                request_count.load(Ordering::SeqCst),
                1,
                "404 Not Found must be terminal and never trigger retries"
            );
            assert_eq!(outcome, RichHydrationOutcome::Unavailable);
            assert!(outcome.is_unavailable());
            assert!(!outcome.is_hydrated());
            assert_eq!(outcome.detail(), None);
            assert_eq!(outcome.into_detail(), None);
        }
    }

    mod given_full_tmdb_unified_payload {
        use super::*;
        use shared::models::{NextEpisodeAirInfo, ProviderDeepLink, TrailerMetadata};

        #[tokio::test]
        async fn it_extracts_gb_streaming_links_youtube_trailer_bbfc_rating_and_rich_fields() {
            let app = Router::new().route(
                "/3/tv/{id}",
                get(|Path(id): Path<String>| async move {
                    assert_eq!(id, "113988");
                    Json(serde_json::json!({
                        "id": 113988,
                        "name": "Slow Horses",
                        "first_air_date": "2022-04-01",
                        "overview": "British espionage drama.",
                        "poster_path": "/poster.jpg",
                        "backdrop_path": "/backdrop.jpg",
                        "tagline": "Spies with nowhere left to fall.",
                        "status": "Returning Series",
                        "genres": [
                            { "id": 18, "name": "Drama" },
                            { "id": 80, "name": "Crime" }
                        ],
                        "episode_run_time": [45, 50],
                        "vote_average": 8.1,
                        "popularity": 145.2,
                        "next_episode_to_air": {
                            "season_number": 4,
                            "episode_number": 2,
                            "name": "Footprints",
                            "air_date": "2024-09-11"
                        },
                        "external_ids": {
                            "imdb_id": "tt5875444",
                            "tvdb_id": 382328
                        },
                        "content_ratings": {
                            "results": [
                                { "iso_3166_1": "US", "rating": "TV-MA" },
                                { "iso_3166_1": "GB", "rating": "15" }
                            ]
                        },
                        "videos": {
                            "results": [
                                {
                                    "key": "vimeo_123",
                                    "site": "Vimeo",
                                    "type": "Trailer",
                                    "name": "Vimeo Trailer",
                                    "official": true
                                },
                                {
                                    "key": "teaser_key",
                                    "site": "YouTube",
                                    "type": "Teaser",
                                    "name": "Teaser",
                                    "official": true
                                },
                                {
                                    "key": "dQw4w9WgXcQ",
                                    "site": "YouTube",
                                    "type": "Trailer",
                                    "name": "Official Trailer",
                                    "official": true
                                }
                            ]
                        },
                        "watch/providers": {
                            "results": {
                                "US": {
                                    "link": "https://www.themoviedb.org/tv/113988/watch?locale=US",
                                    "flatrate": [
                                        { "provider_id": 350, "provider_name": "Apple TV+" }
                                    ]
                                },
                                "GB": {
                                    "link": "https://www.themoviedb.org/tv/113988-slow-horses/watch?locale=GB",
                                    "flatrate": [
                                        { "provider_id": 2, "provider_name": "Apple TV Plus" },
                                        { "provider_id": 999, "provider_name": "Apple TV Plus Amazon Channel" }
                                    ],
                                    "free": [
                                        { "provider_id": 38, "provider_name": "BBC iPlayer" }
                                    ],
                                    "buy": [
                                        { "provider_id": 100, "provider_name": "Apple TV Store" }
                                    ]
                                }
                            }
                        },
                        "seasons": [
                            { "season_number": 0, "episode_count": 2, "name": "Specials" },
                            { "season_number": 1, "episode_count": 2, "name": "Season 1" }
                        ],
                        "season/1": {
                            "episodes": [
                                {
                                    "episode_number": 1,
                                    "name": "Failure's Contagious",
                                    "air_date": "2022-04-01",
                                    "overview": "River Cartwright is exiled to Slough House."
                                },
                                {
                                    "episode_number": 2,
                                    "name": "Work Drinks",
                                    "air_date": "2022-04-01",
                                    "overview": "Lamb investigates the kidnapping."
                                }
                            ]
                        }
                    }))
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let hydrator = TmdbRichHydrator::new().with_base_url(base_url);

            let outcome = hydrator
                .fetch_unified_show_detail("113988")
                .await
                .expect("Expected full hydration to succeed");
            server.abort();

            assert!(outcome.is_hydrated());
            let detail_ref = outcome.detail().expect("Expected detail ref");
            assert_eq!(detail_ref.bbfc_rating.as_deref(), Some("15"));

            let RichHydrationOutcome::Hydrated(payload) = outcome else {
                panic!("Expected Hydrated");
            };

            assert_eq!(payload.id, "113988");
            assert_eq!(payload.title, "Slow Horses");
            assert_eq!(payload.release_year, Some(2022));
            assert_eq!(
                payload.overview.as_deref(),
                Some("British espionage drama.")
            );
            assert_eq!(
                payload.poster_url.as_deref(),
                Some("https://image.tmdb.org/t/p/w500/poster.jpg")
            );
            assert_eq!(
                payload.backdrop_url.as_deref(),
                Some("https://image.tmdb.org/t/p/w1280/backdrop.jpg")
            );
            assert_eq!(
                payload.tagline.as_deref(),
                Some("Spies with nowhere left to fall.")
            );
            assert_eq!(payload.status.as_deref(), Some("Returning Series"));
            assert_eq!(payload.bbfc_rating.as_deref(), Some("15"));
            assert_eq!(payload.genres, vec!["Drama", "Crime"]);
            assert_eq!(payload.episode_run_time, Some(45));
            assert_eq!(payload.vote_average, Some(8.1));
            assert_eq!(payload.popularity, Some(145.2));
            assert_eq!(payload.imdb_id.as_deref(), Some("tt5875444"));
            assert_eq!(payload.tvdb_id.as_deref(), Some("382328"));

            assert_eq!(
                payload.provider_ids,
                vec!["apple_tv_plus".to_string(), "bbc_iplayer".to_string()]
            );
            assert_eq!(
                payload.provider_links,
                vec![
                    ProviderDeepLink {
                        provider_id: "apple_tv_plus".to_string(),
                        provider_name: "Apple TV+".to_string(),
                        icon_slug: Some("apple_tv_plus".to_string()),
                        url: "https://www.themoviedb.org/tv/113988-slow-horses/watch?locale=GB"
                            .to_string(),
                    },
                    ProviderDeepLink {
                        provider_id: "bbc_iplayer".to_string(),
                        provider_name: "BBC iPlayer".to_string(),
                        icon_slug: Some("bbc_iplayer".to_string()),
                        url: "https://www.themoviedb.org/tv/113988-slow-horses/watch?locale=GB"
                            .to_string(),
                    },
                ]
            );

            assert_eq!(
                payload.trailer,
                Some(TrailerMetadata {
                    key: "dQw4w9WgXcQ".to_string(),
                    site: "YouTube".to_string(),
                    name: "Official Trailer".to_string(),
                    official: true,
                })
            );

            assert_eq!(
                payload.next_episode_to_air,
                Some(NextEpisodeAirInfo {
                    season_number: 4,
                    episode_number: 2,
                    name: "Footprints".to_string(),
                    air_date: "2024-09-11".to_string(),
                })
            );

            assert_eq!(payload.seasons.len(), 1);
            assert_eq!(payload.seasons[0].season_number, 1);
            assert_eq!(payload.episodes.len(), 2);
            assert_eq!(payload.episodes[0].name, "Failure's Contagious");
        }
    }

    mod given_zero_episodes_and_missing_seasons_summary {
        use super::*;

        #[tokio::test]
        async fn it_handles_zero_episode_shows_safely_and_synthesizes_seasons_when_summary_omitted()
        {
            let app = Router::new().route(
                "/3/tv/{id}",
                get(|Path(id): Path<String>| async move {
                    match id.as_str() {
                        "zero_ep" => Json(serde_json::json!({
                            "id": "zero_ep",
                            "original_name": "Upcoming Announced Show",
                            "seasons": [
                                { "season_number": 1, "episode_count": 0, "name": "" }
                            ],
                            "season/1": {
                                "episodes": []
                            }
                        })),
                        "synthesized_season" => Json(serde_json::json!({
                            "id": "synthesized_season",
                            "title": "Fallback Title Show",
                            "episode_run_time": 60,
                            "genres": ["Sci-Fi"],
                            "external_ids": {
                                "imdb_id": "none",
                                "tvdb_id": "445566"
                            },
                            "season/1": {
                                "name": "Series 1",
                                "episodes": [
                                    { "episode_number": 0, "name": "Invalid Zero Episode" },
                                    { "episode_number": 1, "name": "  " }
                                ]
                            }
                        })),
                        _ => unreachable!(),
                    }
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let hydrator = TmdbRichHydrator::new()
                .with_base_url(base_url)
                .with_season_count(0);
            assert_eq!(hydrator.max_seasons(), 0);

            let zero_outcome = hydrator
                .fetch_unified_show_detail_for_seasons("zero_ep", 5)
                .await
                .expect("Zero-episode show should hydrate safely");

            let RichHydrationOutcome::Hydrated(zero_payload) = zero_outcome else {
                panic!("Expected Hydrated for zero_ep");
            };
            assert_eq!(zero_payload.title, "Upcoming Announced Show");
            assert!(!zero_payload.has_episodes());
            assert!(zero_payload.episodes.is_empty());
            assert_eq!(zero_payload.seasons.len(), 1);
            assert_eq!(zero_payload.seasons[0].name, "Season 1");
            assert_eq!(zero_payload.seasons[0].episode_count, 0);

            let synth_outcome = hydrator
                .fetch_unified_show_detail_for_seasons("synthesized_season", 2)
                .await
                .expect("Synthesized season show should hydrate safely");
            server.abort();

            let RichHydrationOutcome::Hydrated(synth_payload) = synth_outcome else {
                panic!("Expected Hydrated for synthesized_season");
            };
            assert!(synth_payload.has_episodes());
            assert_eq!(synth_payload.title, "Fallback Title Show");
            assert_eq!(synth_payload.episode_run_time, Some(60));
            assert_eq!(synth_payload.genres, vec!["Sci-Fi"]);
            assert_eq!(synth_payload.imdb_id, None);
            assert_eq!(synth_payload.tvdb_id.as_deref(), Some("445566"));
            assert_eq!(synth_payload.seasons.len(), 1);
            assert_eq!(synth_payload.seasons[0].season_number, 1);
            assert_eq!(synth_payload.seasons[0].episode_count, 1);
            assert_eq!(synth_payload.seasons[0].name, "Series 1");
            assert_eq!(synth_payload.episodes.len(), 1);
            assert_eq!(synth_payload.episodes[0].name, "Episode 1");
        }
    }
}
