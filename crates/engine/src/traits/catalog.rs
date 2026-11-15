use std::collections::HashMap;

use async_trait::async_trait;
use shared::models::{CatalogStats, CatalogSyncMetadata, EngineError, ShowSearchResult};

/// Metadata update payload for a single show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShowMetadataUpdate {
    pub id: String,
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub poster_url: Option<String>,
    pub release_year: Option<u32>,
    pub overview: Option<String>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<String>,
}

/// Catalog store interface for searching and querying show catalog data.
#[async_trait]
pub trait CatalogStore: Send + Sync {
    /// Searches for shows matching the query via FTS5 index.
    async fn search_shows(&self, query: &str) -> Result<Vec<ShowSearchResult>, EngineError>;

    /// Upserts a batch of shows and refreshes the FTS5 index.
    async fn upsert_shows(&self, shows: &[ShowSearchResult]) -> Result<(), EngineError>;

    /// Returns catalog statistics including total show count and last sync timestamp.
    async fn get_catalog_stats(&self) -> Result<CatalogStats, EngineError>;

    /// Retrieves synchronization metadata for the catalog store.
    async fn get_sync_metadata(&self) -> Result<Option<CatalogSyncMetadata>, EngineError>;

    /// Updates synchronization metadata after a sync run.
    async fn set_sync_metadata(&self, metadata: &CatalogSyncMetadata) -> Result<(), EngineError>;

    /// Returns shows needing catalog hydration up to the limit, ordered by popularity.
    async fn get_shows_needing_hydration(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError>;

    /// Updates show metadata (poster_url, release_year, overview, imdb_id, tvdb_id) in the catalog store.
    async fn update_show_metadata(
        &self,
        id: &str,
        poster_url: Option<&str>,
        release_year: Option<u32>,
        overview: Option<&str>,
        imdb_id: Option<&str>,
        tvdb_id: Option<&str>,
    ) -> Result<(), EngineError>;

    /// Updates show metadata in batches. Defaults to updating each item sequentially.
    async fn update_shows_metadata_batch(
        &self,
        updates: &[ShowMetadataUpdate],
    ) -> Result<(), EngineError> {
        for update in updates {
            self.update_show_metadata(
                &update.id,
                update.poster_url.as_deref(),
                update.release_year,
                update.overview.as_deref(),
                update.imdb_id.as_deref(),
                update.tvdb_id.as_deref(),
            )
            .await?;
        }
        Ok(())
    }

    /// Retrieves a single show by its unique identifier, if present.
    async fn get_show_by_id(&self, id: &str) -> Result<Option<ShowSearchResult>, EngineError>;

    /// Finds a show's local TMDB ID using its IMDb ID.
    async fn get_show_id_by_imdb(&self, _imdb_id: &str) -> Result<Option<String>, EngineError> {
        Ok(None)
    }

    /// Returns the raw remote poster URL for a show if known.
    async fn get_raw_poster_url(&self, id: &str) -> Result<Option<String>, EngineError> {
        let show = self.get_show_by_id(id).await?;
        Ok(show.and_then(|s| s.poster_url))
    }

    /// Returns the raw remote backdrop URL for a show if known.
    async fn get_raw_backdrop_url(&self, _id: &str) -> Result<Option<String>, EngineError> {
        Ok(None)
    }

    /// Returns a mapping of existing show identifiers to titles.
    async fn get_existing_show_titles(&self) -> Result<HashMap<String, String>, EngineError> {
        Ok(HashMap::new())
    }

    /// Performs a non-blocking SQLite WAL checkpoint to keep WAL file size bounded.
    async fn checkpoint(&self) -> Result<(), EngineError> {
        Ok(())
    }
}
