use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use shared::models::WorkerLaneStatus;

/// In-memory thread-safe telemetry tracker for an individual worker lane.
#[derive(Debug)]
pub struct LaneTelemetry {
    name: &'static str,
    state: Mutex<String>,
    processed_count: AtomicU64,
    error_count: AtomicU64,
    is_throttled: AtomicBool,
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

    pub fn name(&self) -> &'static str {
        self.name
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

    pub fn processed_count(&self) -> u64 {
        self.processed_count.load(Ordering::Relaxed)
    }

    pub fn error_count(&self) -> u64 {
        self.error_count.load(Ordering::Relaxed)
    }

    pub fn is_throttled(&self) -> bool {
        self.is_throttled.load(Ordering::Relaxed)
    }

    pub fn state_str(&self) -> String {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "idle".to_string())
    }

    pub fn to_status(&self) -> WorkerLaneStatus {
        WorkerLaneStatus {
            name: self.name.to_string(),
            state: self.state_str(),
            processed_count: self.processed_count(),
            error_count: self.error_count(),
            is_throttled: self.is_throttled(),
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
    last_summary_log: Mutex<Option<Instant>>,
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

    pub fn last_summary_log(&self) -> Option<Instant> {
        self.last_summary_log.lock().ok().and_then(|g| *g)
    }

    pub fn record_summary_log(&self, now: Instant) {
        if let Ok(mut guard) = self.last_summary_log.lock() {
            *guard = Some(now);
        }
    }

    pub fn should_emit_summary(&self, interval: Duration) -> bool {
        let mut last = match self.last_summary_log.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        let now = Instant::now();
        if let Some(prev) = *last {
            if now.duration_since(prev) < interval {
                return false;
            }
        }
        *last = Some(now);
        true
    }

    pub fn get_telemetry(&self) -> Vec<WorkerLaneStatus> {
        vec![
            self.metadata.to_status(),
            self.images.to_status(),
            self.episodes.to_status(),
        ]
    }
}
