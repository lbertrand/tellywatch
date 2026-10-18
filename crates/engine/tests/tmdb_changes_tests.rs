use axum::extract::Query;
use axum::routing::get;
use axum::{Json, Router};
use engine::tmdb::changes::TmdbChangesClient;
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

mod when_fetching_changed_show_ids {
    use super::*;

    mod given_24h_date_range_single_page {
        use super::*;

        #[tokio::test]
        async fn it_queries_tv_changes_with_start_and_end_date_and_returns_show_ids() {
            let app = Router::new().route(
                "/3/tv/changes",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    assert_eq!(params.get("start_date").map(String::as_str), Some("2026-10-17"));
                    assert_eq!(params.get("end_date").map(String::as_str), Some("2026-10-18"));
                    Json(serde_json::json!({
                        "results": [
                            { "id": 1399, "adult": false },
                            { "id": 66732, "adult": false }
                        ],
                        "page": 1,
                        "total_pages": 1,
                        "total_results": 2
                    }))
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let client = TmdbChangesClient::new().with_base_url(base_url);

            let ids = client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .expect("Expected single-page changes query to succeed");
            server.abort();

            assert_eq!(ids, vec!["1399".to_string(), "66732".to_string()]);
        }
    }

    mod given_multi_page_changes_response {
        use super::*;

        #[tokio::test]
        async fn it_traverses_all_pages_and_aggregates_unique_show_ids() {
            let requested_pages = std::sync::Arc::new(tokio::sync::Mutex::new(Vec::<u32>::new()));
            let pages_clone = requested_pages.clone();

            let app = Router::new().route(
                "/3/tv/changes",
                get(move |Query(params): Query<HashMap<String, String>>| {
                    let pages = pages_clone.clone();
                    async move {
                        assert_eq!(
                            params.get("start_date").map(String::as_str),
                            Some("2026-10-17")
                        );
                        assert_eq!(
                            params.get("end_date").map(String::as_str),
                            Some("2026-10-18")
                        );
                        let page = params
                            .get("page")
                            .and_then(|p| p.parse::<u32>().ok())
                            .unwrap_or(1);
                        pages.lock().await.push(page);

                        match page {
                            1 => Json(serde_json::json!({
                                "results": [
                                    { "id": 1001, "adult": false },
                                    { "id": "1002", "adult": false }
                                ],
                                "page": 1,
                                "total_pages": 3,
                                "total_results": 5
                            })),
                            2 => Json(serde_json::json!({
                                "results": [
                                    { "id": 1002, "adult": false },
                                    { "id": 1003, "adult": false }
                                ],
                                "page": 2,
                                "total_pages": 3,
                                "total_results": 5
                            })),
                            3 => Json(serde_json::json!({
                                "results": [
                                    { "id": 1004, "adult": false },
                                    { "id": "" },
                                    { "other": 123 }
                                ],
                                "page": 3,
                                "total_pages": 3,
                                "total_results": 5
                            })),
                            _ => panic!("Unexpected page request: {page}"),
                        }
                    }
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let client = TmdbChangesClient::new().with_base_url(base_url);

            let ids = client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .expect("Expected paginated changes query to succeed");
            server.abort();

            assert_eq!(
                ids,
                vec![
                    "1001".to_string(),
                    "1002".to_string(),
                    "1003".to_string(),
                    "1004".to_string()
                ]
            );
            assert_eq!(*requested_pages.lock().await, vec![1, 2, 3]);
        }
    }
}
