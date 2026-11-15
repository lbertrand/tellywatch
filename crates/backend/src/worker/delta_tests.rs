use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use engine::mock::MockShowDetailStore;
use engine::traits::ShowDetailStore;
use shared::models::EngineError;

use super::*;

struct TestChangesProvider {
    result: Result<Vec<String>, EngineError>,
}

#[async_trait]
impl engine::traits::TmdbChangesProvider for TestChangesProvider {
    async fn fetch_changed_show_ids(
        &self,
        _start_date: &str,
        _end_date: &str,
    ) -> Result<Vec<String>, EngineError> {
        match &self.result {
            Ok(ids) => Ok(ids.clone()),
            Err(e) => Err(EngineError::ConnectionFailed(e.to_string())),
        }
    }
}

#[test]
fn test_calculate_24h_date_window() {
    // 2026-10-18 12:00:00 UTC = 1792324800
    let ts = 1792324800;
    let (start_date, end_date) = calculate_24h_date_window(ts);
    assert_eq!(start_date, "2026-10-17");
    assert_eq!(end_date, "2026-10-17");
}

#[test]
fn test_calculate_sweep_window_exact_days_and_gap_clamp() {
    // 2026-10-18 12:00:00 UTC = 1792324800 (yesterday is 2026-10-17)
    let now = 1792324800;

    // 1. First run / None -> 14 completed days default (2026-10-04 to 2026-10-17), gap exceeded
    let (s, e, gap) = calculate_sweep_window(None, now);
    assert_eq!(s, "2026-10-04");
    assert_eq!(e, "2026-10-17");
    assert!(gap);

    // 2. 1 day ago (yesterday) -> 2026-10-17 to 2026-10-17, gap not exceeded
    let last_1d = now - 86400;
    let (s, e, gap) = calculate_sweep_window(Some(last_1d), now);
    assert_eq!(s, "2026-10-17");
    assert_eq!(e, "2026-10-17");
    assert!(!gap);

    // 3. 3 days ago (3 * 86400 = 259200) -> 2026-10-15 to 2026-10-17, gap not exceeded
    let last_3d = now - 3 * 86400;
    let (s, e, gap) = calculate_sweep_window(Some(last_3d), now);
    assert_eq!(s, "2026-10-15");
    assert_eq!(e, "2026-10-17");
    assert!(!gap);

    // 4. 25 days ago (25 * 86400 = 2160000) -> clamped to 14 days (2026-10-04 to 2026-10-17), gap exceeded
    let last_25d = now - 25 * 86400;
    let (s, e, gap) = calculate_sweep_window(Some(last_25d), now);
    assert_eq!(s, "2026-10-04");
    assert_eq!(e, "2026-10-17");
    assert!(gap, "Gap > 14 days must set is_gap_exceeded = true");

    // 5. Same-day force sweep -> start_date clamped to yesterday (2026-10-17 to 2026-10-17)
    let (s, e, gap) = calculate_sweep_window(Some(now), now);
    assert_eq!(s, "2026-10-17");
    assert_eq!(e, "2026-10-17");
    assert!(!gap);
}

#[tokio::test]
async fn test_sweep_delta_changes_empty_list_no_ops() {
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = TestChangesProvider { result: Ok(vec![]) };
    let swept = sweep_delta_changes(&*detail_store, &changes_provider)
        .await
        .unwrap();
    assert!(swept.is_empty());
    assert!(detail_store
        .get_shows_needing_update(10)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn test_run_delta_sweeper_handles_offline_and_shutdown() {
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = Arc::new(TestChangesProvider {
        result: Err(EngineError::ConnectionFailed("DNS failure".to_string())),
    });
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let handle = tokio::spawn(run_delta_sweeper_with_queue(
        detail_store,
        changes_provider,
        None,
        None,
        Duration::from_millis(15),
        shutdown_rx,
    ));

    // Allow ticker to fire at least once with the error
    tokio::time::sleep(Duration::from_millis(40)).await;

    // Supervisor must handle shutdown cleanly without hanging or crashing
    shutdown_tx.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), handle).await;
    assert!(res.is_ok(), "Sweeper must shut down cleanly");
}
