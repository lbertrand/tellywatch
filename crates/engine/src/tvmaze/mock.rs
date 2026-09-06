use async_trait::async_trait;
use shared::models::{EngineError, ScheduleItem};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::traits::ScheduleProvider;

/// In-memory mock implementation of `ScheduleProvider` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockScheduleProvider {
    items: Arc<RwLock<Vec<ScheduleItem>>>,
    fail: Arc<AtomicBool>,
}

impl MockScheduleProvider {
    pub fn new() -> Self {
        Self {
            items: Arc::new(RwLock::new(Vec::new())),
            fail: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn with_items(items: Vec<ScheduleItem>) -> Self {
        Self {
            items: Arc::new(RwLock::new(items)),
            fail: Arc::new(AtomicBool::new(false)),
        }
    }

    pub async fn set_items(&self, items: Vec<ScheduleItem>) {
        let mut guard = self.items.write().await;
        *guard = items;
    }

    pub async fn set_failure(&self, fail: bool) {
        self.fail.store(fail, Ordering::SeqCst);
    }
}

#[async_trait]
impl ScheduleProvider for MockScheduleProvider {
    async fn fetch_uk_schedule(&self) -> Result<Vec<ScheduleItem>, EngineError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(EngineError::ConnectionFailed(
                "Mock TVMaze schedule fetch failed".to_string(),
            ));
        }
        Ok(self.items.read().await.clone())
    }
}
