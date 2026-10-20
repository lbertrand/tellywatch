use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use shared::models::WorkerLaneStatus;

/// In-memory thread-safe telemetry tracker for an individual worker lane.
#[derive(Debug)]
pub struct LaneTelemetry {
    pub name: &'static str,
    pub state: Mutex<String>,
    pub processed_count: AtomicU64,
    pub error_count: AtomicU64,
    pub is_throttled: AtomicBool,
}

impl LaneTelemetry {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            state: Mutex::new("idle".to_string()),
            processed_count: AtomicU64::new(0),
            error_count: AtomicU64::new(0),
            is_throttled: AtomicBool::new(false),
        }
    }

    pub fn set_state(&self, new_state: &str) {
        if let Ok(mut state) = self.state.lock() {
            *state = new_state.to_string();
        }
    }

    pub fn record_processed(&self, count: u64) {
        self.processed_count.fetch_add(count, Ordering::Relaxed);
    }

    pub fn record_error(&self) {
        self.error_count.fetch_add(1, Ordering::Relaxed);
        self.set_state("error");
    }

    pub fn set_throttled(&self, throttled: bool) {
        self.is_throttled.store(throttled, Ordering::Relaxed);
        if throttled {
            self.set_state("throttled");
        }
    }

    pub fn to_status(&self) -> WorkerLaneStatus {
        let state = self
            .state
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "idle".to_string());
        WorkerLaneStatus {
            name: self.name.to_string(),
            state,
            processed_count: self.processed_count.load(Ordering::Relaxed),
            error_count: self.error_count.load(Ordering::Relaxed),
            is_throttled: self.is_throttled.load(Ordering::Relaxed),
        }
    }
}

/// Shared coordinator telemetry encompassing the 3 distinct worker lanes:
/// 1. Metadata
/// 2. Images
/// 3. Episodes
#[derive(Debug)]
pub struct CoordinatorTelemetry {
    pub metadata: LaneTelemetry,
    pub images: LaneTelemetry,
    pub episodes: LaneTelemetry,
    pub last_summary_log: Mutex<Option<Instant>>,
}

impl Default for CoordinatorTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl CoordinatorTelemetry {
    pub fn new() -> Self {
        Self {
            metadata: LaneTelemetry::new("Metadata"),
            images: LaneTelemetry::new("Images"),
            episodes: LaneTelemetry::new("Episodes"),
            last_summary_log: Mutex::new(None),
        }
    }

    pub fn get_telemetry(&self) -> Vec<WorkerLaneStatus> {
        vec![
            self.metadata.to_status(),
            self.images.to_status(),
            self.episodes.to_status(),
        ]
    }
}
