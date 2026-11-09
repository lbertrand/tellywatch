use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::ACCEPT;
use serde::Deserialize;
use shared::models::{EngineError, TrendingShowCard};
use sqlx::{Pool, Sqlite};

use crate::tmdb::client::{DEFAULT_TIMEOUT_SECS, DEFAULT_TMDB_BASE_URL};
use crate::tmdb::details::{DEFAULT_TMDB_BACKDROP_BASE_URL, DEFAULT_TMDB_POSTER_BASE_URL};
use crate::traits::ConfigStore;

#[derive(Debug, Deserialize)]
struct TmdbTrendingItem {
    id: serde_json::Value,
    #[serde(alias = "title")]
    name: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
    #[serde(default)]
    backdrop_path: Option<String>,
    #[serde(default)]
    popularity: Option<f64>,
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    provider_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct TmdbTrendingResponse {
    results: Vec<TmdbTrendingItem>,
}

/// Production TMDB weekly trending provider.
#[derive(Clone)]
pub struct TrendingProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    config_store: Option<Arc<dyn ConfigStore>>,
}

impl std::fmt::Debug for TrendingProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrendingProvider")
            .field("base_url", &self.base_url)
            .field("has_api_key", &self.api_key.is_some())
            .field("has_config_store", &self.config_store.is_some())
            .finish()
    }
}

impl Default for TrendingProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl TrendingProvider {
    /// Creates a new `TrendingProvider` with default settings.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .build()
            .unwrap_or_default();

        Self {
            client,
            base_url: DEFAULT_TMDB_BASE_URL.to_string(),
            api_key: None,
            config_store: None,
        }
    }

    /// Sets a custom base URL.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets an explicit TMDB API key.
    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    /// Sets a configuration store for dynamic API key resolution.
    pub fn with_config_store(mut self, config_store: Arc<dyn ConfigStore>) -> Self {
        self.config_store = Some(config_store);
        self
    }

    /// Sets a custom reqwest client.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Resolves the TMDB API key from explicit configuration or backing `ConfigStore`.
    pub async fn resolve_api_key(&self) -> Option<String> {
        let inline = self
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty());
        if let Some(key) = inline {
            return Some(key.to_string());
        }
        let key = self
            .config_store
            .as_ref()?
            .get_tmdb_api_key()
            .await
            .ok()??;
        (!key.trim().is_empty()).then(|| key.trim().to_string())
    }

    /// Queries TMDB `/3/trending/tv/week` to fetch the current week's trending television shows.
    pub async fn fetch_weekly_trending(
        &self,
        api_key: &str,
    ) -> Result<Vec<TrendingShowCard>, EngineError> {
        let url = format!("{}/3/trending/tv/week", self.base_url.trim_end_matches('/'));

        let mut request = self.client.get(&url).header(ACCEPT, "application/json");

        let trimmed_key = api_key.trim();
        if trimmed_key.starts_with("eyJ") {
            request = request.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {trimmed_key}"),
            );
        } else {
            request = request.query(&[("api_key", trimmed_key)]);
        }

        let response = request.send().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed to query TMDB trending: {e}"))
        })?;

        if !response.status().is_success() {
            return Err(EngineError::ConnectionFailed(format!(
                "TMDB trending request failed with HTTP {}",
                response.status()
            )));
        }

        let parsed: TmdbTrendingResponse = response.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed to parse TMDB trending response: {e}"))
        })?;

        let cards = parsed
            .results
            .into_iter()
            .map(|item| {
                let id = match item.id {
                    serde_json::Value::Number(n) => n.to_string(),
                    serde_json::Value::String(s) => s,
                    other => other.to_string(),
                };
                let title = item.name.unwrap_or_else(|| "Unknown".to_string());
                let poster_url = item.poster_path.map(|path| {
                    if path.starts_with("http://") || path.starts_with("https://") {
                        path
                    } else {
                        format!("{}{}", DEFAULT_TMDB_POSTER_BASE_URL, path)
                    }
                });
                let backdrop_url = item.backdrop_path.map(|path| {
                    if path.starts_with("http://") || path.starts_with("https://") {
                        path
                    } else {
                        format!("{}{}", DEFAULT_TMDB_BACKDROP_BASE_URL, path)
                    }
                });

                TrendingShowCard {
                    id,
                    title,
                    poster_url,
                    backdrop_url,
                    provider_ids: item.provider_ids.unwrap_or_default(),
                    popularity: item.popularity,
                    overview: item.overview,
                    in_watchlist: false,
                }
            })
            .collect();

        Ok(cards)
    }

    /// Fetches UK watch providers for a specific show from TMDB `/3/tv/{id}/watch/providers`.
    pub async fn fetch_uk_watch_providers(
        &self,
        show_id: &str,
        api_key: &str,
    ) -> Result<Vec<String>, EngineError> {
        let url = format!(
            "{}/3/tv/{}/watch/providers",
            self.base_url.trim_end_matches('/'),
            show_id.trim()
        );

        let mut request = self.client.get(&url).header(ACCEPT, "application/json");

        let trimmed_key = api_key.trim();
        if trimmed_key.starts_with("eyJ") {
            request = request.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {trimmed_key}"),
            );
        } else {
            request = request.query(&[("api_key", trimmed_key)]);
        }

        let response = request.send().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed to query TMDB watch providers: {e}"))
        })?;

        if !response.status().is_success() {
            return Err(EngineError::ConnectionFailed(format!(
                "TMDB watch providers request failed with HTTP {}",
                response.status()
            )));
        }

        let json: serde_json::Value = response.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed to parse TMDB watch providers: {e}"))
        })?;

        let (provider_ids, _) =
            crate::tmdb::details_parser::parse_gb_watch_providers(&json, show_id);
        Ok(provider_ids)
    }

    /// Queries TMDB weekly UK trending shows, filters them to user-enabled subscriptions,
    /// and persists the results into the local SQLite `trending_shows` cache.
    pub async fn refresh_trending_cache(
        &self,
        pool: &Pool<Sqlite>,
        api_key: &str,
    ) -> Result<usize, EngineError> {
        let mut cards = self.fetch_weekly_trending(api_key).await?;

        // 1. Fetch enabled subscription provider IDs
        let enabled_providers: HashSet<String> =
            sqlx::query_scalar("SELECT provider_id FROM user_subscriptions WHERE is_enabled = 1")
                .fetch_all(pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?
                .into_iter()
                .collect();

        if enabled_providers.is_empty() {
            // When no providers enabled, clear cache and return 0
            sqlx::query("DELETE FROM trending_shows")
                .execute(pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
            return Ok(0);
        }

        // 2. Resolve provider_ids for cards if not already set
        for card in &mut cards {
            if card.provider_ids.is_empty() {
                let row: Option<(String,)> =
                    sqlx::query_as("SELECT provider_ids FROM shows WHERE id = ?")
                        .bind(&card.id)
                        .fetch_optional(pool)
                        .await
                        .unwrap_or(None);

                if let Some((json,)) = row {
                    if let Ok(provider_ids) = serde_json::from_str::<Vec<String>>(&json) {
                        card.provider_ids = provider_ids;
                    }
                }

                if card.provider_ids.is_empty() {
                    let provider_rows: Vec<(String,)> =
                        sqlx::query_as("SELECT provider_id FROM show_providers WHERE show_id = ?")
                            .bind(&card.id)
                            .fetch_all(pool)
                            .await
                            .unwrap_or_default();

                    card.provider_ids = provider_rows
                        .into_iter()
                        .map(|(provider_id,)| provider_id)
                        .collect();
                }

                if card.provider_ids.is_empty() {
                    if let Ok(providers) = self.fetch_uk_watch_providers(&card.id, api_key).await {
                        card.provider_ids = providers;
                    }
                }

                if !card.provider_ids.is_empty() {
                    let json_str = serde_json::to_string(&card.provider_ids)
                        .unwrap_or_else(|_| "[]".to_string());
                    let _ = sqlx::query("UPDATE shows SET provider_ids = ? WHERE id = ?")
                        .bind(&json_str)
                        .bind(&card.id)
                        .execute(pool)
                        .await;
                }
            }
        }

        // 3. Filter to shows matching at least one enabled provider
        let filtered: Vec<TrendingShowCard> = cards
            .into_iter()
            .filter(|show_card| {
                show_card
                    .provider_ids
                    .iter()
                    .any(|provider_id| enabled_providers.contains(provider_id))
            })
            .collect();

        // 4. Update SQLite trending_shows cache
        let mut conn = pool
            .acquire()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let res = async {
            sqlx::query("DELETE FROM trending_shows")
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

            for (ranking_index, card) in filtered.iter().enumerate() {
                let provider_ids_json =
                    serde_json::to_string(&card.provider_ids).unwrap_or_else(|_| "[]".to_string());
                let rank = (ranking_index + 1) as i64;

                sqlx::query(
                    r#"
                    INSERT INTO trending_shows (id, title, poster_url, backdrop_url, provider_ids, popularity, overview, rank, updated_at)
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
                    "#,
                )
                .bind(&card.id)
                .bind(&card.title)
                .bind(&card.poster_url)
                .bind(&card.backdrop_url)
                .bind(&provider_ids_json)
                .bind(card.popularity)
                .bind(&card.overview)
                .bind(rank)
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
            }

            sqlx::query("COMMIT")
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

            Ok::<(), EngineError>(())
        }
        .await;

        if res.is_err() {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
        }

        res?;

        Ok(filtered.len())
    }
}
