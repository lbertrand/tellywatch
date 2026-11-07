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
    assert_eq!(end_date, "2026-10-18");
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

    let handle = tokio::spawn(run_delta_sweeper(
        detail_store,
        changes_provider,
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
