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
}
