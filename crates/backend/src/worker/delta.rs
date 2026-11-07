use std::sync::Arc;
use std::time::Duration;

use engine::traits::{ShowDetailStore, TmdbChangesProvider};
use shared::models::EngineError;

/// Calculates the 24h date window `(start_date, end_date)` in `YYYY-MM-DD` format.
pub fn calculate_24h_date_window(now_secs: u64) -> (String, String) {
    let end_days = now_secs / 86400;
    let (ey, em, ed) = engine::pure::daily_export::days_to_ymd(end_days);
    let start_days = now_secs.saturating_sub(86400) / 86400;
    let (sy, sm, sd) = engine::pure::daily_export::days_to_ymd(start_days);
    (
        format!("{sy:04}-{sm:02}-{sd:02}"),
        format!("{ey:04}-{em:02}-{ed:02}"),
    )
}

/// Sweeps TMDB changes for the past 24 hours and flags modified series with `needs_update = 1`.
pub async fn sweep_delta_changes(
    detail_store: &dyn ShowDetailStore,
    changes_provider: &dyn TmdbChangesProvider,
) -> Result<Vec<String>, EngineError> {
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let (start_date, end_date) = calculate_24h_date_window(now_secs);
    let changed_ids = changes_provider
        .fetch_changed_show_ids(&start_date, &end_date)
        .await?;
    if !changed_ids.is_empty() {
        detail_store.mark_show_stale_for_delta(&changed_ids).await?;
        tracing::info!(
            "TMDB delta sweeper marked {} show(s) stale for re-hydration",
            changed_ids.len()
        );
    }
    Ok(changed_ids)
}

/// Runs the automated 24h recurring TMDB delta sweeper background loop.
pub(crate) async fn run_delta_sweeper(
    detail_store: Arc<dyn ShowDetailStore>,
    changes_provider: Arc<dyn TmdbChangesProvider>,
    interval: Duration,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut ticker = tokio::time::interval(interval);
    ticker.tick().await;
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
                match sweep_delta_changes(&*detail_store, &*changes_provider).await {
                    Ok(ids) => {
                        tracing::debug!(
                            "Worker coordinator completed 24h delta sweep: {} show(s) marked stale",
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
