use std::sync::Arc;
use std::time::Instant;

use engine::StorageEngine;

/// Application state shared across Axum routes.
#[derive(Clone)]
pub struct ServerState {
    pub engine: Arc<dyn StorageEngine>,
    pub start_time: Instant,
}

impl ServerState {
    pub fn new(engine: Arc<dyn StorageEngine>) -> Self {
        Self {
            engine,
            start_time: Instant::now(),
        }
    }

    pub fn uptime_seconds(&self) -> u64 {
        self.start_time.elapsed().as_secs()
    }
}
