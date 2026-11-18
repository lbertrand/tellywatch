use std::collections::HashMap;

use async_trait::async_trait;
use shared::models::{EngineError, ShowAvailability};

/// Unified UK availability resolver interface for individual shows and batched watchlist queries.
#[async_trait]
pub trait ShowAvailabilityStore: Send + Sync {
    /// Resolves regional UK availability for a single show ID (detail page or post-toggle refresh).
    async fn get_show_availability(&self, show_id: &str) -> Result<ShowAvailability, EngineError>;

    /// Batched availability resolution for N shows (watchlist & dashboard).
    async fn get_show_availability_batch(
        &self,
        show_ids: &[String],
    ) -> Result<HashMap<String, ShowAvailability>, EngineError>;
}
