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
}
