use std::collections::HashMap;

use async_trait::async_trait;
use shared::models::{
    CatalogStats, CatalogSyncMetadata, EngineError, EpisodeSyncStatus, ShowSearchResult,
};

/// Target show for artwork caching (poster and/or backdrop).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShowArtworkTarget {
    pub id: String,
    pub poster_url: Option<String>,
    pub poster_status: i64,
    pub backdrop_url: Option<String>,
    pub backdrop_status: i64,
}

/// Metadata update payload for a single show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShowMetadataUpdate {
    pub id: String,
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub poster_url: Option<String>,
    pub release_year: Option<u32>,
    pub overview: Option<String>,
    pub poster_status: Option<PosterStatus>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<String>,
    pub metadata_status: Option<ShowSyncStatus>,
}

/// Poster resolution state persisted in `shows.poster_status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PosterStatus {
    /// Poster is only available at the remote TMDB URL.
    Remote,
    /// Poster file is cached locally.
    Cached,
    /// No poster exists for this show.
    Unavailable,
}

impl PosterStatus {
    /// Database representation of this status.
    pub const fn as_db_value(self) -> i64 {
        match self {
            PosterStatus::Remote => 0,
            PosterStatus::Cached => 1,
            PosterStatus::Unavailable => 2,
        }
    }

    /// Convert from database integer representation.
    pub const fn from_db_value(val: i64) -> Self {
        match val {
            1 => PosterStatus::Cached,
            2 => PosterStatus::Unavailable,
            _ => PosterStatus::Remote,
        }
    }
}

/// Status of show synchronization for worker pacing and resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowSyncStatus {
    /// Not yet processed or using remote fallback (0). Candidate for worker queries.
    Pending,
    /// Processed successfully (1). Metadata populated or image saved to disk.
    Completed,
    /// Terminal state (2). Content missing upstream / no poster available. Never retried.
    Unavailable,
}

impl ShowSyncStatus {
    /// Database representation of this status.
    pub const fn as_db_value(self) -> i64 {
        match self {
            ShowSyncStatus::Pending => 0,
            ShowSyncStatus::Completed => 1,
            ShowSyncStatus::Unavailable => 2,
        }
    }

    /// Convert from database integer representation.
    pub const fn from_db_value(val: i64) -> Self {
        match val {
            1 => ShowSyncStatus::Completed,
            2 => ShowSyncStatus::Unavailable,
            _ => ShowSyncStatus::Pending,
        }
    }
}

impl From<PosterStatus> for ShowSyncStatus {
    fn from(status: PosterStatus) -> Self {
        match status {
            PosterStatus::Remote => ShowSyncStatus::Pending,
            PosterStatus::Cached => ShowSyncStatus::Completed,
            PosterStatus::Unavailable => ShowSyncStatus::Unavailable,
        }
    }
}

impl From<ShowSyncStatus> for PosterStatus {
    fn from(status: ShowSyncStatus) -> Self {
        match status {
            ShowSyncStatus::Pending => PosterStatus::Remote,
            ShowSyncStatus::Completed => PosterStatus::Cached,
            ShowSyncStatus::Unavailable => PosterStatus::Unavailable,
        }
    }
}

impl From<EpisodeSyncStatus> for ShowSyncStatus {
    fn from(status: EpisodeSyncStatus) -> Self {
        match status {
            EpisodeSyncStatus::Pending => ShowSyncStatus::Pending,
            EpisodeSyncStatus::Completed => ShowSyncStatus::Completed,
            EpisodeSyncStatus::Unavailable => ShowSyncStatus::Unavailable,
        }
    }
}

impl From<ShowSyncStatus> for EpisodeSyncStatus {
    fn from(status: ShowSyncStatus) -> Self {
        match status {
            ShowSyncStatus::Pending => EpisodeSyncStatus::Pending,
            ShowSyncStatus::Completed => EpisodeSyncStatus::Completed,
            ShowSyncStatus::Unavailable => EpisodeSyncStatus::Unavailable,
        }
    }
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

    /// Returns unhydrated popular show IDs up to the specified limit.
    async fn get_unhydrated_popular_shows(&self, limit: usize) -> Result<Vec<String>, EngineError>;

    /// Returns unhydrated popular shows with their existing metadata up to the specified limit.
    async fn get_unhydrated_shows_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let ids = self.get_unhydrated_popular_shows(limit).await?;
        let mut shows = Vec::with_capacity(ids.len());
        for id in &ids {
            if let Some(show) = self.get_show_by_id(id).await? {
                shows.push(show);
            }
        }
        Ok(shows)
    }

    /// Returns shows needing metadata enrichment (where overview is null) up to the limit.
    async fn get_shows_needing_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        self.get_unhydrated_shows_metadata(limit).await
    }

    /// Returns shows missing metadata (where metadata_status = 0) up to the limit.
    async fn get_shows_missing_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        self.get_shows_needing_metadata(limit).await
    }

    /// Returns shows needing full catalog hydration (missing metadata or missing episodes) up to the limit.
    async fn get_shows_needing_hydration(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        self.get_shows_missing_metadata(limit).await
    }

    /// Returns shows with remote poster URLs needing local caching up to the limit.
    async fn get_shows_needing_image_cache(
        &self,
        _limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        Ok(Vec::new())
    }

    /// Returns shows needing artwork caching (poster and/or backdrop) up to the limit.
    async fn get_shows_needing_artwork_cache(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowArtworkTarget>, EngineError> {
        let shows = self.get_shows_needing_image_cache(limit).await?;
        Ok(shows
            .into_iter()
            .map(|s| ShowArtworkTarget {
                id: s.id,
                poster_url: s.poster_url,
                poster_status: 0,
                backdrop_url: None,
                backdrop_status: 2,
            })
            .collect())
    }

    /// Marks a show's backdrop as cached (backdrop_status = 1).
    async fn mark_backdrop_cached(&self, _show_id: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Marks a show's backdrop as unavailable (backdrop_status = 2).
    async fn mark_backdrop_unavailable(&self, _show_id: &str) -> Result<(), EngineError> {
        Ok(())
    }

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

    /// Marks the specified show identifiers as having their posters locally cached.
    async fn mark_posters_cached(&self, _ids: &[String]) -> Result<(), EngineError> {
        Ok(())
    }

    /// Marks the specified show identifiers as needing their posters locally cached (poster_status = 0).
    async fn mark_posters_uncached(&self, _ids: &[String]) -> Result<(), EngineError> {
        Ok(())
    }

    /// Performs a non-blocking SQLite WAL checkpoint to keep WAL file size bounded.
    async fn checkpoint(&self) -> Result<(), EngineError> {
        Ok(())
    }
}
