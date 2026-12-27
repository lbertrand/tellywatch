use async_trait::async_trait;
use shared::models::{EngineError, IgnoredShowEntry};

/// Persistence interface for user-ignored shows hidden from Home and Schedule views.
#[async_trait]
pub trait IgnoredShowStore: Send + Sync {
    /// Returns all ignored shows ordered alphabetically by title.
    async fn get_ignored_shows(&self) -> Result<Vec<IgnoredShowEntry>, EngineError>;

    /// Adds or updates an ignored show by `show_id` and/or `title`.
    async fn add_ignored_show(
        &self,
        show_id: Option<&str>,
        title: &str,
        poster_url: Option<&str>,
    ) -> Result<IgnoredShowEntry, EngineError>;

    /// Removes an ignored show by its database row ID, returning `true` if a row was deleted.
    async fn remove_ignored_show(&self, id: i64) -> Result<bool, EngineError>;

    /// Removes ignored show rows matching `show_id` and/or `title`, returning the deleted count.
    async fn remove_ignored_show_by_key(
        &self,
        show_id: Option<&str>,
        title: Option<&str>,
    ) -> Result<u64, EngineError>;
}
