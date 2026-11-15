use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use shared::models::WorkerLaneStatus;

/// In-memory thread-safe telemetry tracker for an individual worker lane.
#[derive(Debug)]
pub struct LaneTelemetry {
    name: &'static str,
    state: Mutex<String>,
    active_workers: AtomicUsize,
    processed_count: AtomicU64,
    error_count: AtomicU64,
    is_throttled: AtomicBool,
}

/// RAII guard tracking an active worker inside a [`LaneTelemetry`] lane.
pub struct ActiveWorkerGuard<'a> {
    lane: &'a LaneTelemetry,
}

impl Drop for ActiveWorkerGuard<'_> {
    fn drop(&mut self) {
        self.lane.worker_finished();
    }
}

impl LaneTelemetry {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            state: Mutex::new("idle".to_string()),
            active_workers: AtomicUsize::new(0),
            processed_count: AtomicU64::new(0),
            error_count: AtomicU64::new(0),
            is_throttled: AtomicBool::new(false),
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Marks one worker as actively executing work in this lane and returns an RAII guard
    /// that transitions the lane back to `"idle"` only when the last active worker finishes.
    pub fn enter_active(&self) -> ActiveWorkerGuard<'_> {
        self.active_workers.fetch_add(1, Ordering::AcqRel);
        self.set_state("active");
        ActiveWorkerGuard { lane: self }
    }

    fn worker_finished(&self) {
        let prev = self.active_workers.fetch_sub(1, Ordering::AcqRel);
        if prev == 1 {
            if let Ok(mut state) = self.state.lock() {
                if *state == "active" {
                    *state = "idle".to_string();
                }
            }
        }
    }

    /// Transitions the lane state to `"idle"` only if no workers are currently active.
    pub fn set_idle_if_none_active(&self) {
        if self.active_workers.load(Ordering::Acquire) == 0 {
            self.set_state("idle");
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

/// Shared coordinator telemetry for unified catalog and season/episode hydration.
#[derive(Debug)]
pub struct CoordinatorTelemetry {
    pub catalog: LaneTelemetry,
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
            catalog: LaneTelemetry::new("Catalog Data"),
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

    pub fn get_telemetry(&self) -> Vec<WorkerLaneStatus> {
        vec![self.catalog.to_status()]
    }
}
