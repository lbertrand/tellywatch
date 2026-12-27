use async_trait::async_trait;
use shared::models::EngineError;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::pure::streaming_availability::{
    StreamingAvailabilitySyncMetadata, StreamingUpcomingDrop,
};
use crate::traits::StreamingAvailabilityStore;

/// In-memory mock implementation of `StreamingAvailabilityStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockStreamingAvailabilityStore {
    drops: Arc<RwLock<Vec<StreamingUpcomingDrop>>>,
    metadata: Arc<RwLock<Option<StreamingAvailabilitySyncMetadata>>>,
}

impl MockStreamingAvailabilityStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn drops(&self) -> Vec<StreamingUpcomingDrop> {
        self.drops.read().await.clone()
    }
}

#[async_trait]
impl StreamingAvailabilityStore for MockStreamingAvailabilityStore {
    async fn replace_streaming_upcoming_drops(
        &self,
        region: &str,
        drops: &[StreamingUpcomingDrop],
        synced_at: &str,
    ) -> Result<usize, EngineError> {
        *self.drops.write().await = drops.to_vec();
        *self.metadata.write().await = Some(StreamingAvailabilitySyncMetadata {
            region: region.to_uppercase(),
            last_synced_at: synced_at.to_string(),
            item_count: drops.len() as u64,
        });
        Ok(drops.len())
    }

    async fn get_streaming_availability_sync_metadata(
        &self,
    ) -> Result<Option<StreamingAvailabilitySyncMetadata>, EngineError> {
        Ok(self.metadata.read().await.clone())
    }

    async fn clear_streaming_upcoming_drops(&self) -> Result<u64, EngineError> {
        let mut guard = self.drops.write().await;
        let count = guard.len() as u64;
        guard.clear();
        *self.metadata.write().await = None;
        Ok(count)
    }
}
