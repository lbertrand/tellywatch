use async_trait::async_trait;
use shared::models::{EngineError, ShowSearchResult};
use std::sync::Arc;

use crate::traits::{CatalogStore, PosterStatus};

/// Mock implementation of `CatalogStore` for unit and integration testing.
#[derive(Debug, Clone, Default)]
pub struct MockCatalogStore {
    shows: Arc<tokio::sync::RwLock<Vec<ShowSearchResult>>>,
    metadata: Arc<tokio::sync::RwLock<Option<shared::models::CatalogSyncMetadata>>>,
    cached_posters: Arc<tokio::sync::RwLock<std::collections::HashSet<String>>>,
    query_error: Arc<std::sync::atomic::AtomicBool>,
}

impl MockCatalogStore {
    /// Creates a new empty `MockCatalogStore`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the mock store to simulate a query failure on `get_shows_needing_metadata`.
    pub fn with_query_error(self) -> Self {
        self.query_error
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self
    }
}

#[async_trait]
impl CatalogStore for MockCatalogStore {
    async fn search_shows(&self, query: &str) -> Result<Vec<ShowSearchResult>, EngineError> {
        let guard = self.shows.read().await;
        let query_lower = query.trim().to_lowercase();
        if query_lower.is_empty() {
            return Ok(Vec::new());
        }
        let mut results: Vec<ShowSearchResult> = guard
            .iter()
            .filter(|show| {
                show.title.to_lowercase().contains(&query_lower)
                    || show
                        .overview
                        .as_ref()
                        .map(|o| o.to_lowercase().contains(&query_lower))
                        .unwrap_or(false)
            })
            .cloned()
            .collect();
        results.sort_by(|a, b| {
            b.popularity
                .unwrap_or(0.0)
                .partial_cmp(&a.popularity.unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        results.truncate(20);
        Ok(results)
    }

    async fn upsert_shows(&self, shows: &[ShowSearchResult]) -> Result<(), EngineError> {
        let mut guard = self.shows.write().await;
        for show in shows {
            if let Some(pos) = guard.iter().position(|existing| existing.id == show.id) {
                guard[pos] = show.clone();
            } else {
                guard.push(show.clone());
            }
        }
        Ok(())
    }

    async fn get_catalog_stats(&self) -> Result<shared::models::CatalogStats, EngineError> {
        let guard = self.shows.read().await;
        let detailed_count = guard
            .iter()
            .filter(|s| {
                s.overview.is_some()
                    || s.poster_url
                        .as_deref()
                        .map(|u| !u.is_empty())
                        .unwrap_or(false)
            })
            .count() as u64;
        let cached_count = guard
            .iter()
            .filter(|s| {
                s.poster_url
                    .as_deref()
                    .map(|u| u.starts_with("/api/v1/images/posters/"))
                    .unwrap_or(false)
            })
            .count() as u64;
        let total_images = (guard.len() * 2) as u64;
        let meta_guard = self.metadata.read().await;
        Ok(shared::models::CatalogStats {
            total_shows: guard.len() as u64,
            detailed_shows: detailed_count,
            last_synced_at: meta_guard.as_ref().map(|m| m.last_synced_at.clone()),
            cached_images: cached_count,
            total_images,
            shows_with_episodes: 0,
            pending_updates: 0,
        })
    }

    async fn get_sync_metadata(
        &self,
    ) -> Result<Option<shared::models::CatalogSyncMetadata>, EngineError> {
        let guard = self.metadata.read().await;
        Ok(guard.clone())
    }

    async fn set_sync_metadata(
        &self,
        metadata: &shared::models::CatalogSyncMetadata,
    ) -> Result<(), EngineError> {
        let mut guard = self.metadata.write().await;
        *guard = Some(metadata.clone());
        Ok(())
    }

    async fn get_unhydrated_popular_shows(&self, limit: usize) -> Result<Vec<String>, EngineError> {
        let guard = self.shows.read().await;
        let mut unhydrated: Vec<&ShowSearchResult> = guard
            .iter()
            .filter(|show| match &show.poster_url {
                Some(url) => url != "none" && !url.starts_with('/'),
                None => true,
            })
            .collect();
        unhydrated.sort_by(|a, b| {
            b.popularity
                .unwrap_or(0.0)
                .partial_cmp(&a.popularity.unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let ids = unhydrated
            .into_iter()
            .take(limit)
            .map(|s| s.id.clone())
            .collect();
        Ok(ids)
    }

    async fn update_show_metadata(
        &self,
        id: &str,
        poster_url: Option<&str>,
        release_year: Option<u32>,
        overview: Option<&str>,
        imdb_id: Option<&str>,
        tvdb_id: Option<&str>,
    ) -> Result<(), EngineError> {
        let mut guard = self.shows.write().await;
        if let Some(show) = guard.iter_mut().find(|s| s.id == id) {
            if let Some(url) = poster_url {
                show.poster_url = Some(url.to_string());
            }
            if let Some(year) = release_year {
                show.release_year = Some(year);
            }
            if let Some(ov) = overview {
                show.overview = Some(ov.to_string());
            }
            if let Some(imdb) = imdb_id {
                show.imdb_id = Some(imdb.to_string());
            }
            if let Some(tvdb) = tvdb_id {
                show.tvdb_id = Some(tvdb.to_string());
            }
        }
        Ok(())
    }

    async fn get_show_id_by_imdb(&self, imdb_id: &str) -> Result<Option<String>, EngineError> {
        let guard = self.shows.read().await;
        for (id, show) in guard.iter().map(|s| (s.id.clone(), s)) {
            if show.imdb_id.as_deref() == Some(imdb_id) {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    async fn get_show_by_id(&self, id: &str) -> Result<Option<ShowSearchResult>, EngineError> {
        let guard = self.shows.read().await;
        let cached = self.cached_posters.read().await;
        Ok(guard.iter().find(|s| s.id == id).map(|s| {
            let mut res = s.clone();
            if cached.contains(&s.id) {
                res.poster_url = Some(format!("/api/v1/images/posters/{id}.jpg"));
            }
            res
        }))
    }

    async fn get_shows_needing_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        if self.query_error.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "catalog query failure".to_string(),
            ));
        }
        let guard = self.shows.read().await;
        Ok(guard
            .iter()
            .filter(|s| s.overview.is_none() || s.poster_url.is_none())
            .take(limit)
            .cloned()
            .collect())
    }

    async fn get_shows_needing_image_cache(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let shows = self.shows.read().await;
        let cached = self.cached_posters.read().await;
        Ok(shows
            .iter()
            .filter(|s| {
                !cached.contains(&s.id)
                    && s.poster_url
                        .as_deref()
                        .map(|u| u.starts_with("http"))
                        .unwrap_or(false)
            })
            .take(limit)
            .cloned()
            .collect())
    }

    async fn mark_posters_cached(&self, ids: &[String]) -> Result<(), EngineError> {
        let mut cached = self.cached_posters.write().await;
        cached.extend(ids.iter().cloned());
        Ok(())
    }

    async fn mark_posters_uncached(&self, ids: &[String]) -> Result<(), EngineError> {
        let mut cached = self.cached_posters.write().await;
        for id in ids {
            cached.remove(id);
        }
        Ok(())
    }

    async fn update_shows_metadata_batch(
        &self,
        updates: &[crate::traits::ShowMetadataUpdate],
    ) -> Result<(), EngineError> {
        let mut guard = self.shows.write().await;
        let mut cached = self.cached_posters.write().await;
        for u in updates {
            if let Some(show) = guard.iter_mut().find(|s| s.id == u.id) {
                if let Some(ref t) = u.title {
                    show.title = t.clone();
                }
                if let Some(ref p) = u.poster_url {
                    show.poster_url = Some(p.clone());
                }
                if let Some(y) = u.release_year {
                    show.release_year = Some(y);
                }
                if let Some(ref o) = u.overview {
                    show.overview = Some(o.clone());
                }
                if let Some(ref imdb) = u.imdb_id {
                    show.imdb_id = Some(imdb.clone());
                }
                if let Some(ref tvdb) = u.tvdb_id {
                    show.tvdb_id = Some(tvdb.clone());
                }
                match u.poster_status {
                    Some(PosterStatus::Cached) => {
                        cached.insert(u.id.clone());
                    }
                    Some(PosterStatus::Remote | PosterStatus::Unavailable) => {
                        cached.remove(&u.id);
                    }
                    None => {}
                }
            }
        }
        Ok(())
    }

    async fn get_raw_poster_url(&self, id: &str) -> Result<Option<String>, EngineError> {
        let guard = self.shows.read().await;
        Ok(guard
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.poster_url.clone()))
    }

    async fn get_existing_show_titles(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, EngineError> {
        let guard = self.shows.read().await;
        let map = guard
            .iter()
            .map(|s| (s.id.clone(), s.title.clone()))
            .collect();
        Ok(map)
    }
}
