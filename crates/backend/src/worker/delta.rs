use std::sync::Arc;
use std::time::Duration;

use engine::traits::{ShowDetailStore, TmdbChangesProvider, WatchlistStore};
use shared::models::EngineError;

/// Maximum allowable change window supported by TMDB `/3/tv/changes` in seconds (14 days).
pub const MAX_TMDB_CHANGES_WINDOW_SECS: u64 = 14 * 86400;

/// Calculates the sweep date window `(start_date, end_date, is_gap_exceeded)` in `YYYY-MM-DD` format.
///
/// Always targets completed UTC days ending at yesterday (`(now_secs / 86400).saturating_sub(1)`).
///
/// If `last_sweep_secs` is provided:
/// - If `now_secs - last_sweep_secs > 14 days`, clamps start date to `now_secs - 14 days` and sets `is_gap_exceeded = true`.
/// - Otherwise, sets start date to `last_sweep_secs` (clamped to at most `end_days`) and `is_gap_exceeded = false`.
///
/// If `last_sweep_secs` is None (first run or reset):
/// - Defaults to maximum 14 days: `now_secs - 14 days`, `is_gap_exceeded = true`.
pub fn calculate_sweep_window(
    last_sweep_secs: Option<u64>,
    now_secs: u64,
) -> (String, String, bool) {
    let (start_secs, is_gap_exceeded) = match last_sweep_secs {
        Some(last_ts) => {
            let elapsed = now_secs.saturating_sub(last_ts);
            if elapsed > MAX_TMDB_CHANGES_WINDOW_SECS {
                (now_secs.saturating_sub(MAX_TMDB_CHANGES_WINDOW_SECS), true)
            } else {
                (last_ts, false)
            }
        }
        None => (now_secs.saturating_sub(MAX_TMDB_CHANGES_WINDOW_SECS), true),
    };

    let end_days = (now_secs / 86400).saturating_sub(1);
    let start_days = (start_secs / 86400).min(end_days);
    let (sy, sm, sd) = engine::pure::daily_export::days_to_ymd(start_days);
    let (ey, em, ed) = engine::pure::daily_export::days_to_ymd(end_days);

    (
        format!("{sy:04}-{sm:02}-{sd:02}"),
        format!("{ey:04}-{em:02}-{ed:02}"),
        is_gap_exceeded,
    )
}

/// Backwards-compatible helper calculating a 24h window.
pub fn calculate_24h_date_window(now_secs: u64) -> (String, String) {
    let (start, end, _) = calculate_sweep_window(Some(now_secs.saturating_sub(86400)), now_secs);
    (start, end)
}

/// Sweeps TMDB changes for the past 24 hours and flags modified series with `needs_update = 1`.
pub async fn sweep_delta_changes(
    detail_store: &dyn ShowDetailStore,
    changes_provider: &dyn TmdbChangesProvider,
) -> Result<Vec<String>, EngineError> {
    sweep_delta_changes_with_queue(detail_store, changes_provider, None).await
}

/// Sweeps TMDB changes, marks shows stale, and enqueues jobs into `tmdb_jobs` if queue_store is provided.
pub async fn sweep_delta_changes_with_queue(
    detail_store: &dyn ShowDetailStore,
    changes_provider: &dyn TmdbChangesProvider,
    queue_store: Option<&dyn engine::QueueStore>,
) -> Result<Vec<String>, EngineError> {
    sweep_delta_changes_full(detail_store, changes_provider, queue_store, None).await
}

/// Sweeps TMDB changes using an explicit sweep window `(last_sweep_secs, now_secs)`.
pub async fn sweep_delta_changes_with_window(
    detail_store: &dyn ShowDetailStore,
    changes_provider: &dyn TmdbChangesProvider,
    queue_store: Option<&dyn engine::QueueStore>,
    watchlist_store: Option<&dyn WatchlistStore>,
    last_sweep_secs: Option<u64>,
    now_secs: u64,
) -> Result<Vec<String>, EngineError> {
    let (start_date, end_date, is_gap_exceeded) = calculate_sweep_window(last_sweep_secs, now_secs);

    // 1. If gap exceeded 14 days, changelog history was broken: catch up all Watchlist shows!
    if is_gap_exceeded {
        if let Some(w) = watchlist_store {
            if let Ok(watchlist_ids) = w.get_watchlist_show_ids().await {
                if !watchlist_ids.is_empty() {
                    detail_store
                        .mark_show_stale_for_delta(&watchlist_ids)
                        .await?;
                    if let Some(q) = queue_store {
                        let jobs: Vec<(&str, &str, i32, i32, f64)> = watchlist_ids
                            .iter()
                            .map(|id| ("show", id.as_str(), -1, 10, 0.0))
                            .collect();
                        let _ = q.push_tmdb_jobs_batch(&jobs).await;
                    }
                    tracing::info!(
                        "Delta sweep gap exceeded 14 days: queued {} watchlist show(s) for priority catch-up",
                        watchlist_ids.len()
                    );
                }
            }
        }
    }

    // 2. Fetch single 14-day (or exact elapsed days) delta query
    let changed_ids = changes_provider
        .fetch_changed_show_ids(&start_date, &end_date)
        .await?;

    if !changed_ids.is_empty() {
        detail_store.mark_show_stale_for_delta(&changed_ids).await?;
        if let Some(q) = queue_store {
            let jobs: Vec<(&str, &str, i32, i32, f64)> = changed_ids
                .iter()
                .map(|id| ("show", id.as_str(), -1, 10, 0.0))
                .collect();
            let _ = q.push_tmdb_jobs_batch(&jobs).await;
        }
        tracing::info!(
            "TMDB delta sweeper ({start_date} to {end_date}) marked and queued {} show(s) for re-hydration",
            changed_ids.len()
        );
    }

    Ok(changed_ids)
}

/// Sweeps TMDB changes using dynamic history since `last_delta_sweep_at` (max 14 days),
/// catches up all watchlist shows if the gap exceeded 14 days, and records the new sweep timestamp.
pub async fn sweep_delta_changes_full(
    detail_store: &dyn ShowDetailStore,
    changes_provider: &dyn TmdbChangesProvider,
    queue_store: Option<&dyn engine::QueueStore>,
    watchlist_store: Option<&dyn WatchlistStore>,
) -> Result<Vec<String>, EngineError> {
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let last_sweep_secs = detail_store
        .get_last_delta_sweep_at()
        .await
        .ok()
        .flatten()
        .and_then(|ts| engine::pure::daily_export::parse_rfc3339_to_timestamp(&ts));

    let changed_ids = sweep_delta_changes_with_window(
        detail_store,
        changes_provider,
        queue_store,
        watchlist_store,
        last_sweep_secs,
        now_secs,
    )
    .await?;

    // Record last_delta_sweep_at timestamp
    let now_iso = engine::pure::daily_export::format_rfc3339(now_secs);
    let _ = detail_store.set_last_delta_sweep_at(&now_iso).await;

    Ok(changed_ids)
}

/// Runs the automated 24h recurring TMDB delta sweeper background loop.
pub(crate) async fn run_delta_sweeper_with_queue(
    detail_store: Arc<dyn ShowDetailStore>,
    changes_provider: Arc<dyn TmdbChangesProvider>,
    queue_store: Option<Arc<dyn engine::QueueStore>>,
    watchlist_store: Option<Arc<dyn WatchlistStore>>,
    interval: Duration,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut ticker = tokio::time::interval(interval);
    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            _ = ticker.tick() => {
                match sweep_delta_changes_full(
                    &*detail_store,
                    &*changes_provider,
                    queue_store.as_deref(),
                    watchlist_store.as_deref(),
                ).await {
                    Ok(ids) => {
                        tracing::info!(
                            "Worker coordinator completed delta sweep: {} show(s) marked stale",
                            ids.len()
                        );
                    }
                    Err(e) => {
                        tracing::warn!("Worker coordinator delta sweeper transient error: {e}");
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "delta_tests.rs"]
mod tests;
