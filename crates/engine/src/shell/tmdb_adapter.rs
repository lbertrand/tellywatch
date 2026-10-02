use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use shared::models::{EngineError, ScheduleItem};
use std::time::Duration;

use crate::traits::MetadataProvider;

pub const DEFAULT_TMDB_BASE_URL: &str = "https://api.themoviedb.org";
pub const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Provider model for TMDB watch provider response.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TmdbWatchProvider {
    pub provider_id: u32,
    pub provider_name: String,
    #[serde(default)]
    pub logo_path: Option<String>,
    #[serde(default)]
    pub display_priority: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct TmdbWatchProvidersResponse {
    pub results: Vec<TmdbWatchProvider>,
}

/// Production TMDB schedule adapter implementing `MetadataProvider`.
#[derive(Debug, Clone)]
pub struct TmdbScheduleAdapter {
    client: reqwest::Client,
    base_url: String,
    region: String,
}

impl Default for TmdbScheduleAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl TmdbScheduleAdapter {
    /// Creates a new `TmdbScheduleAdapter` with default settings.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .build()
            .unwrap_or_default();

        Self {
            client,
            base_url: DEFAULT_TMDB_BASE_URL.to_string(),
            region: "GB".to_string(),
        }
    }

    /// Sets a custom base URL.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets the target watch region.
    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = region.into();
        self
    }

    /// Returns the target watch region.
    pub fn region(&self) -> &str {
        &self.region
    }

    /// Sets a custom request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        self
    }

    /// Sets a custom reqwest client.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Returns the configured base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Fetches available watch providers from TMDB `/3/watch/providers/tv` for the specified region.
    pub async fn fetch_watch_providers(
        &self,
        api_key: &str,
        region: &str,
    ) -> Result<Vec<TmdbWatchProvider>, EngineError> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "TMDB API key is empty or missing (HTTP 401)".to_string(),
            ));
        }

        let url = format!(
            "{}/3/watch/providers/tv",
            self.base_url.trim_end_matches('/')
        );

        let mut req = self
            .client
            .get(&url)
            .header(reqwest::header::ACCEPT, "application/json")
            .query(&[("watch_region", region)]);

        if trimmed_key.starts_with("eyJ") {
            req = req.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {trimmed_key}"),
            );
        } else {
            req = req.query(&[("api_key", trimmed_key)]);
        }

        let resp = req.send().await.map_err(|err| {
            EngineError::ConnectionFailed(format!("TMDB network request failed: {err}"))
        })?;

        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(EngineError::ConnectionFailed(
                "TMDB request unauthorized (HTTP 401)".to_string(),
            ));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(EngineError::ConnectionFailed(
                "TMDB request rate limited (HTTP 429)".to_string(),
            ));
        }
        if !status.is_success() {
            return Err(EngineError::ConnectionFailed(format!(
                "TMDB request failed with status HTTP {status}"
            )));
        }

        let body: TmdbWatchProvidersResponse = resp.json().await.map_err(|err| {
            EngineError::DatabaseError(format!("Failed to parse TMDB watch providers JSON: {err}"))
        })?;

        Ok(body.results)
    }
}

/// Maps canonical UK provider identifier to TMDB UK watch provider ID.
pub fn map_provider_to_tmdb_id(provider_id: &str) -> Option<u32> {
    match provider_id {
        "apple_tv_plus" => Some(2),
        "netflix_uk" => Some(8),
        "prime_video_uk" => Some(9),
        "sky_tv" => Some(29),
        "bbc_iplayer" => Some(38),
        "now_tv" => Some(39),
        "itvx" => Some(41),
        "channel4" => Some(103),
        "disney_plus_uk" => Some(337),
        "paramount_plus" => Some(531),
        _ => None,
    }
}

/// Maps TMDB UK watch provider ID to canonical provider tuple:
/// `(provider_id, provider_name, is_free_to_air)`
pub fn map_tmdb_id_to_provider(tmdb_id: u32) -> Option<(&'static str, &'static str, bool)> {
    match tmdb_id {
        2 => Some(("apple_tv_plus", "Apple TV+", false)),
        8 => Some(("netflix_uk", "Netflix UK", false)),
        9 => Some(("prime_video_uk", "Prime Video UK", false)),
        29 => Some(("sky_tv", "Sky TV", false)),
        38 => Some(("bbc_iplayer", "BBC iPlayer", true)),
        39 => Some(("now_tv", "NOW", false)),
        41 => Some(("itvx", "ITVX", true)),
        103 => Some(("channel4", "Channel 4", true)),
        337 => Some(("disney_plus_uk", "Disney+ UK", false)),
        531 => Some(("paramount_plus", "Paramount+", false)),
        _ => None,
    }
}

#[derive(Debug, Deserialize)]
struct TmdbDiscoverResponse {
    #[allow(dead_code)]
    pub page: Option<u32>,
    pub results: Vec<TmdbDiscoverShow>,
}

#[derive(Debug, Deserialize)]
struct TmdbDiscoverShow {
    pub id: i64,
    pub name: Option<String>,
    pub first_air_date: Option<String>,
    pub poster_path: Option<String>,
    pub overview: Option<String>,
}

#[async_trait]
impl MetadataProvider for TmdbScheduleAdapter {
    async fn fetch_streaming_schedule(
        &self,
        api_key: &str,
        providers: &[String],
    ) -> Result<Vec<ScheduleItem>, EngineError> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "TMDB API key is empty or missing (HTTP 401)".to_string(),
            ));
        }

        let mut items = Vec::new();

        for provider_id in providers {
            let Some(tmdb_provider_id) = map_provider_to_tmdb_id(provider_id) else {
                continue;
            };

            let provider_info = map_tmdb_id_to_provider(tmdb_provider_id);
            let (canon_id, canon_name, is_free_to_air) =
                provider_info.unwrap_or((provider_id.as_str(), provider_id.as_str(), false));

            let url = format!("{}/3/discover/tv", self.base_url.trim_end_matches('/'));

            let mut req = self
                .client
                .get(&url)
                .header(reqwest::header::ACCEPT, "application/json")
                .query(&[
                    ("watch_region", self.region.as_str()),
                    ("with_watch_providers", &tmdb_provider_id.to_string()),
                ]);

            if trimmed_key.starts_with("eyJ") {
                req = req.header(
                    reqwest::header::AUTHORIZATION,
                    format!("Bearer {trimmed_key}"),
                );
            } else {
                req = req.query(&[("api_key", trimmed_key)]);
            }

            let resp = req.send().await.map_err(|err| {
                EngineError::ConnectionFailed(format!("TMDB network request failed: {err}"))
            })?;

            let status = resp.status();
            if status == reqwest::StatusCode::UNAUTHORIZED {
                return Err(EngineError::ConnectionFailed(
                    "TMDB request unauthorized (HTTP 401)".to_string(),
                ));
            }
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                return Err(EngineError::ConnectionFailed(
                    "TMDB request rate limited (HTTP 429)".to_string(),
                ));
            }
            if !status.is_success() {
                return Err(EngineError::ConnectionFailed(format!(
                    "TMDB request failed with status HTTP {status}"
                )));
            }

            let discover_body: TmdbDiscoverResponse = resp.json().await.map_err(|err| {
                EngineError::DatabaseError(format!("Failed to parse TMDB discover JSON: {err}"))
            })?;

            for show in discover_body.results {
                let poster_url = show.poster_path.map(|p| {
                    if p.starts_with("http://") || p.starts_with("https://") {
                        p
                    } else {
                        format!("https://image.tmdb.org/t/p/w500{}", p)
                    }
                });

                let deep_link = Some(format!("https://www.themoviedb.org/tv/{}", show.id));

                items.push(ScheduleItem {
                    id: format!("tmdb_{}", show.id),
                    show_title: show.name.unwrap_or_else(|| "Unknown Show".to_string()),
                    episode_title: "Streaming Drop".to_string(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: show.first_air_date.unwrap_or_default(),
                    air_time: "00:00".to_string(),
                    provider_id: canon_id.to_string(),
                    provider_name: canon_name.to_string(),
                    is_free_to_air,
                    deep_link,
                    poster_url,
                    description: show.overview,
                });
            }
        }

        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::Router;
    use tokio::net::TcpListener;

    async fn spawn_test_server(app: Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("Failed to bind ephemeral test server port");
        let addr = listener.local_addr().expect("Failed to get local address");
        tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("Test server failed");
        });
        format!("http://{}", addr)
    }

    #[tokio::test]
    async fn test_adapter_builder_and_getters() {
        let client = reqwest::Client::new();
        let adapter = TmdbScheduleAdapter::new()
            .with_base_url("https://custom.api.tmdb.org")
            .with_timeout(Duration::from_secs(5))
            .with_client(client);

        assert_eq!(adapter.base_url(), "https://custom.api.tmdb.org");

        let default_adapter = TmdbScheduleAdapter::default();
        assert_eq!(default_adapter.base_url(), DEFAULT_TMDB_BASE_URL);
    }

    #[tokio::test]
    async fn test_empty_key_returns_connection_failed() {
        let adapter = TmdbScheduleAdapter::new();
        let res = adapter
            .fetch_streaming_schedule("   ", &["apple_tv_plus".into()])
            .await;
        assert!(res.is_err());
        assert!(res.unwrap_err().to_string().contains("empty or missing"));
    }

    #[tokio::test]
    async fn test_unmapped_provider_skipped() {
        let adapter = TmdbScheduleAdapter::new().with_base_url("http://127.0.0.1:1");
        let res = adapter
            .fetch_streaming_schedule("key", &["nonexistent_provider".into()])
            .await;
        assert!(res.is_ok());
        assert_eq!(res.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn test_non_success_response_returns_error() {
        let app = Router::new().route(
            "/3/discover/tv",
            get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "Server Error").into_response() }),
        );
        let base_url = spawn_test_server(app).await;
        let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

        let res = adapter
            .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
            .await;
        assert!(res.is_err());
        assert!(res.unwrap_err().to_string().contains("HTTP 500"));
    }

    #[tokio::test]
    async fn test_invalid_json_returns_database_error() {
        let app = Router::new().route(
            "/3/discover/tv",
            get(|| async {
                (
                    StatusCode::OK,
                    [("content-type", "application/json")],
                    "not-valid-json",
                )
                    .into_response()
            }),
        );
        let base_url = spawn_test_server(app).await;
        let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

        let res = adapter
            .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
            .await;
        assert!(res.is_err());
        assert!(res.unwrap_err().to_string().contains("Failed to parse"));
    }

    #[test]
    fn test_map_tmdb_id_to_provider_all_variants() {
        assert_eq!(
            map_tmdb_id_to_provider(2),
            Some(("apple_tv_plus", "Apple TV+", false))
        );
        assert_eq!(
            map_tmdb_id_to_provider(8),
            Some(("netflix_uk", "Netflix UK", false))
        );
        assert_eq!(
            map_tmdb_id_to_provider(9),
            Some(("prime_video_uk", "Prime Video UK", false))
        );
        assert_eq!(
            map_tmdb_id_to_provider(29),
            Some(("sky_tv", "Sky TV", false))
        );
        assert_eq!(
            map_tmdb_id_to_provider(38),
            Some(("bbc_iplayer", "BBC iPlayer", true))
        );
        assert_eq!(map_tmdb_id_to_provider(39), Some(("now_tv", "NOW", false)));
        assert_eq!(map_tmdb_id_to_provider(41), Some(("itvx", "ITVX", true)));
        assert_eq!(
            map_tmdb_id_to_provider(103),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_tmdb_id_to_provider(337),
            Some(("disney_plus_uk", "Disney+ UK", false))
        );
        assert_eq!(map_tmdb_id_to_provider(9999), None);
    }

    #[tokio::test]
    async fn test_fetch_streaming_schedule_network_failure() {
        let adapter = TmdbScheduleAdapter::new()
            .with_base_url("http://127.0.0.1:1")
            .with_timeout(Duration::from_millis(50));
        let res = adapter
            .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
            .await;
        assert!(res.is_err());
        assert!(res
            .unwrap_err()
            .to_string()
            .contains("network request failed"));
    }

    #[tokio::test]
    async fn test_fetch_streaming_schedule_handles_fallback_fields() {
        let app = Router::new().route(
            "/3/discover/tv",
            get(|| async {
                let body = r#"{
                    "page": 1,
                    "results": [
                        {
                            "id": 101,
                            "name": null,
                            "first_air_date": null,
                            "poster_path": "https://custom-cdn.com/show.jpg"
                        },
                        {
                            "id": 102,
                            "name": "Show Without Poster",
                            "first_air_date": "2024-05-15",
                            "poster_path": null
                        }
                    ]
                }"#;
                (StatusCode::OK, [("content-type", "application/json")], body).into_response()
            }),
        );
        let base_url = spawn_test_server(app).await;
        let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

        let items = adapter
            .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
            .await
            .unwrap();

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].show_title, "Unknown Show");
        assert_eq!(items[0].air_date, "");
        assert_eq!(
            items[0].poster_url.as_deref(),
            Some("https://custom-cdn.com/show.jpg")
        );
        assert_eq!(items[1].show_title, "Show Without Poster");
        assert_eq!(items[1].poster_url, None);
    }

    #[tokio::test]
    async fn test_fetch_watch_providers_success() {
        let app = Router::new().route(
            "/3/watch/providers/tv",
            get(
                |axum::extract::Query(params): axum::extract::Query<
                    std::collections::HashMap<String, String>,
                >| async move {
                    assert_eq!(params.get("watch_region").map(|s| s.as_str()), Some("GB"));
                    assert_eq!(
                        params.get("api_key").map(|s| s.as_str()),
                        Some("test_api_key")
                    );

                    let body = r#"{
                    "results": [
                        {
                            "provider_id": 8,
                            "provider_name": "Netflix",
                            "logo_path": "/pbpMk2JmcoNnQwx5JGpXngfoWtp.jpg",
                            "display_priority": 1
                        },
                        {
                            "provider_id": 337,
                            "provider_name": "Disney Plus",
                            "logo_path": "/7rwgEs15tFwyR9NPQ5vpzxTj19Q.jpg",
                            "display_priority": 2
                        }
                    ]
                }"#;
                    (StatusCode::OK, [("content-type", "application/json")], body).into_response()
                },
            ),
        );
        let base_url = spawn_test_server(app).await;
        let adapter = TmdbScheduleAdapter::new()
            .with_base_url(base_url)
            .with_region("GB");

        assert_eq!(adapter.region(), "GB");

        let providers = adapter
            .fetch_watch_providers("test_api_key", "GB")
            .await
            .expect("fetch_watch_providers should succeed");

        assert_eq!(providers.len(), 2);
        assert_eq!(providers[0].provider_id, 8);
        assert_eq!(providers[0].provider_name, "Netflix");
        assert_eq!(
            providers[0].logo_path.as_deref(),
            Some("/pbpMk2JmcoNnQwx5JGpXngfoWtp.jpg")
        );
        assert_eq!(providers[0].display_priority, Some(1));

        assert_eq!(providers[1].provider_id, 337);
        assert_eq!(providers[1].provider_name, "Disney Plus");
    }

    #[tokio::test]
    async fn test_fetch_watch_providers_unauthorized_and_rate_limited() {
        let app = Router::new()
            .route(
                "/401/3/watch/providers/tv",
                get(|| async { (StatusCode::UNAUTHORIZED, "Unauthorized").into_response() }),
            )
            .route(
                "/429/3/watch/providers/tv",
                get(|| async { (StatusCode::TOO_MANY_REQUESTS, "Rate limited").into_response() }),
            );
        let base_url = spawn_test_server(app).await;

        let adapter_401 = TmdbScheduleAdapter::new().with_base_url(format!("{base_url}/401"));
        let res_401 = adapter_401.fetch_watch_providers("bad_key", "GB").await;
        assert!(res_401.is_err());
        assert!(res_401.unwrap_err().to_string().contains("HTTP 401"));

        let adapter_429 = TmdbScheduleAdapter::new().with_base_url(format!("{base_url}/429"));
        let res_429 = adapter_429.fetch_watch_providers("key", "GB").await;
        assert!(res_429.is_err());
        assert!(res_429.unwrap_err().to_string().contains("HTTP 429"));

        let adapter = TmdbScheduleAdapter::new();
        let res_empty = adapter.fetch_watch_providers("  ", "GB").await;
        assert!(res_empty.is_err());
        assert!(res_empty
            .unwrap_err()
            .to_string()
            .contains("empty or missing"));
    }
}
