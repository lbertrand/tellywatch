use async_trait::async_trait;
use shared::models::EngineError;

use crate::pure::streaming_availability::{
    StreamingAvailabilitySyncMetadata, StreamingUpcomingDrop,
};

/// Persistence interface for Streaming Availability (`motn:%` rows in `schedule_items`) and sync metadata.
#[async_trait]
pub trait StreamingAvailabilityStore: Send + Sync {
    /// Atomically replaces all `motn:%` schedule items and updates sync metadata.
    async fn replace_streaming_upcoming_drops(
        &self,
        region: &str,
        drops: &[StreamingUpcomingDrop],
        synced_at: &str,
    ) -> Result<usize, EngineError>;

    /// Returns the most recent Streaming Availability sync metadata, if any.
    async fn get_streaming_availability_sync_metadata(
        &self,
    ) -> Result<Option<StreamingAvailabilitySyncMetadata>, EngineError>;

    /// Clears all `motn:%` schedule items and resets sync metadata.
    async fn clear_streaming_upcoming_drops(&self) -> Result<u64, EngineError>;
}
