#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::settings::catalog_status::{
    execute_catalog_sync, format_catalog_count, format_last_synced, format_sync_outcome_badge,
    handle_sync_click_action, CatalogStatusCard, CatalogStatusCardProps, CatalogSyncResult,
};
use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, SyncOutcome, SyncResponse};

/// Interactive driver simulating user actions and verifying event wiring for CatalogStatusCard.
pub struct CatalogStatusInteractiveDriver {
    pub total_shows: RwSignal<u64>,
    pub last_synced_at: RwSignal<Option<String>>,
    pub sync_outcome: RwSignal<Option<String>>,
    pub is_syncing: RwSignal<bool>,
    pub sync_error: RwSignal<Option<String>>,
    pub sync_click_count: RwSignal<usize>,
    pub on_sync_now: Callback<()>,
}

impl Default for CatalogStatusInteractiveDriver {
    fn default() -> Self {
        Self::new(0, None, None)
    }
}

impl CatalogStatusInteractiveDriver {
    pub fn new(
        initial_total_shows: u64,
        initial_last_synced: Option<String>,
        initial_outcome: Option<String>,
    ) -> Self {
        let total_shows = RwSignal::new(initial_total_shows);
        let last_synced_at = RwSignal::new(initial_last_synced);
        let sync_outcome = RwSignal::new(initial_outcome);
        let is_syncing = RwSignal::new(false);
        let sync_error = RwSignal::new(None::<String>);
        let sync_click_count = RwSignal::new(0);
        let on_sync_now = Callback::new(move |()| {
            sync_click_count.update(|c| *c += 1);
        });

        Self {
            total_shows,
            last_synced_at,
            sync_outcome,
            is_syncing,
            sync_error,
            sync_click_count,
            on_sync_now,
        }
    }

    pub fn render(&self) -> String {
        CatalogStatusCard(CatalogStatusCardProps {
            initial_total_shows: None,
            initial_last_synced_at: None,
            initial_outcome: None,
            is_syncing: Some(self.is_syncing),
            total_shows: Some(self.total_shows),
            last_synced_at: Some(self.last_synced_at),
            sync_outcome: Some(self.sync_outcome),
            sync_error: Some(self.sync_error),
            on_sync_now: Some(self.on_sync_now),
        })
        .into_view()
        .to_html()
    }

    pub fn dispatch_sync_click(&self) {
        // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
        // direct browser DOM events (`web_sys::MouseEvent`) cannot be dispatched without a live browser DOM.
        // Operational wiring is verified by invoking the sync click handler.
        handle_sync_click_action(
            Some(self.on_sync_now),
            self.is_syncing,
            self.total_shows,
            self.last_synced_at,
            self.sync_outcome,
            self.sync_error,
        );
    }

    pub async fn trigger_sync_with<F, Fut>(&self, sync_fn: F) -> bool
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = CatalogSyncResult>,
    {
        self.dispatch_sync_click();
        execute_catalog_sync(
            self.is_syncing,
            self.total_shows,
            self.last_synced_at,
            self.sync_outcome,
            self.sync_error,
            sync_fn,
        )
        .await
    }
}

#[test]
fn test_format_catalog_count() {
    assert_eq!(format_catalog_count(0), "0 shows");
    assert_eq!(format_catalog_count(1), "1 show");
    assert_eq!(format_catalog_count(42), "42 shows");
    assert_eq!(format_catalog_count(1250), "1,250 shows");
}

#[test]
fn test_format_last_synced() {
    assert_eq!(format_last_synced(None), "Never synced");
    assert_eq!(format_last_synced(Some("")), "Never synced");
    assert_eq!(format_last_synced(Some("   ")), "Never synced");
    assert_eq!(
        format_last_synced(Some("2026-09-19T20:00:00Z")),
        "2026-09-19 20:00:00 UTC"
    );
    assert_eq!(
        format_last_synced(Some("2026-09-19T20:00:00+00:00")),
        "2026-09-19 20:00:00 UTC"
    );
    assert_eq!(
        format_last_synced(Some("2026-09-19 20:00:00")),
        "2026-09-19 20:00:00"
    );
}

#[test]
fn test_format_sync_outcome_badge() {
    let (cls_none, text_none) = format_sync_outcome_badge(None);
    assert_eq!(cls_none, "status-idle");
    assert_eq!(text_none, "Idle");

    let (cls_success, text_success) = format_sync_outcome_badge(Some("success"));
    assert_eq!(cls_success, "status-success");
    assert_eq!(text_success, "Synced");

    let (cls_partial, text_partial) = format_sync_outcome_badge(Some("partial_failure"));
    assert_eq!(cls_partial, "status-partial");
    assert_eq!(text_partial, "Partial");

    let (cls_failed, text_failed) = format_sync_outcome_badge(Some("failed"));
    assert_eq!(cls_failed, "status-failed");
    assert_eq!(text_failed, "Failed");

    let (cls_failed2, text_failed2) = format_sync_outcome_badge(Some("FAILURE"));
    assert_eq!(cls_failed2, "status-failed");
    assert_eq!(text_failed2, "Failed");

    let (cls_partial2, text_partial2) = format_sync_outcome_badge(Some("partial"));
    assert_eq!(cls_partial2, "status-partial");
    assert_eq!(text_partial2, "Partial");
}

#[tokio::test]
async fn renders_catalog_status_card_with_defaults() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let html = CatalogStatusCard(CatalogStatusCardProps {
                initial_total_shows: None,
                initial_last_synced_at: None,
                initial_outcome: None,
                is_syncing: None,
                total_shows: None,
                last_synced_at: None,
                sync_outcome: None,
                sync_error: None,
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("catalog-status-card"));
            assert!(html.contains("Catalog Status"));
            assert!(html.contains("0 shows"));
            assert!(html.contains("Never synced"));
            assert!(html.contains("Sync Now"));
            assert!(html.contains("btn-sync-now"));
        })
        .await;
}

#[tokio::test]
async fn renders_catalog_status_card_with_populated_signals() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let total_shows = RwSignal::new(1250);
            let last_synced_at = RwSignal::new(Some("2026-09-19T20:00:00Z".to_string()));
            let sync_outcome = RwSignal::new(Some("success".to_string()));
            let is_syncing = RwSignal::new(false);
            let sync_error = RwSignal::new(None::<String>);

            let html = CatalogStatusCard(CatalogStatusCardProps {
                initial_total_shows: Some(1250),
                initial_last_synced_at: Some("2026-09-19T20:00:00Z".to_string()),
                initial_outcome: Some("success".to_string()),
                is_syncing: Some(is_syncing),
                total_shows: Some(total_shows),
                last_synced_at: Some(last_synced_at),
                sync_outcome: Some(sync_outcome),
                sync_error: Some(sync_error),
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("1,250 shows"));
            assert!(html.contains("2026-09-19 20:00:00 UTC"));
            assert!(html.contains("status-success"));
            assert!(html.contains("Synced"));
        })
        .await;
}

#[tokio::test]
async fn renders_catalog_status_card_syncing_state() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let is_syncing = RwSignal::new(true);

            let html = CatalogStatusCard(CatalogStatusCardProps {
                initial_total_shows: None,
                initial_last_synced_at: None,
                initial_outcome: None,
                is_syncing: Some(is_syncing),
                total_shows: None,
                last_synced_at: None,
                sync_outcome: None,
                sync_error: None,
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("disabled"));
            assert!(html.contains("Syncing..."));
        })
        .await;
}

#[tokio::test]
async fn renders_catalog_status_card_error_state() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let sync_error = RwSignal::new(Some("Network timeout during catalog sync".to_string()));

            let html = CatalogStatusCard(CatalogStatusCardProps {
                initial_total_shows: None,
                initial_last_synced_at: None,
                initial_outcome: None,
                is_syncing: None,
                total_shows: None,
                last_synced_at: None,
                sync_outcome: None,
                sync_error: Some(sync_error),
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("catalog-sync-error"));
            assert!(html.contains("Network timeout during catalog sync"));
        })
        .await;
}

#[tokio::test]
async fn test_execute_catalog_sync_success_flow() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let is_syncing = RwSignal::new(false);
    let total_shows = RwSignal::new(0);
    let last_synced_at = RwSignal::new(None::<String>);
    let sync_outcome = RwSignal::new(None::<String>);
    let sync_error = RwSignal::new(None::<String>);

    let success = execute_catalog_sync(
        is_syncing,
        total_shows,
        last_synced_at,
        sync_outcome,
        sync_error,
        || async {
            CatalogSyncResult::Success(
                SyncResponse {
                    status: "ok".into(),
                    outcome: SyncOutcome::Success,
                },
                CatalogStatusResponse {
                    total_shows: 500,
                    last_synced_at: Some("2026-09-19T22:00:00Z".into()),
                    sync_metadata: None,
                    stats: Default::default(),
                    is_syncing: false,
                },
            )
        },
    )
    .await;

    assert!(success);
    assert!(!is_syncing.get());
    assert_eq!(total_shows.get(), 500);
    assert_eq!(
        last_synced_at.get(),
        Some("2026-09-19T22:00:00Z".to_string())
    );
    assert_eq!(sync_outcome.get(), Some("success".to_string()));
    assert_eq!(sync_error.get(), None);
}

#[tokio::test]
async fn test_execute_catalog_sync_error_flow() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let is_syncing = RwSignal::new(false);
    let total_shows = RwSignal::new(10);
    let last_synced_at = RwSignal::new(Some("old_date".into()));
    let sync_outcome = RwSignal::new(Some("success".into()));
    let sync_error = RwSignal::new(None::<String>);

    let success = execute_catalog_sync(
        is_syncing,
        total_shows,
        last_synced_at,
        sync_outcome,
        sync_error,
        || async { CatalogSyncResult::Error("500 Internal Server Error".into()) },
    )
    .await;

    assert!(!success);
    assert!(!is_syncing.get());
    assert_eq!(total_shows.get(), 10);
    assert_eq!(
        sync_error.get(),
        Some("Failed to synchronize catalog: 500 Internal Server Error".into())
    );
}

#[tokio::test]
async fn renders_catalog_status_card_failed_sync_badge_styling() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = CatalogStatusInteractiveDriver::new(0, None, None);
            let initial_html = driver.render();
            assert!(initial_html.contains("0 shows"));
            assert!(initial_html.contains("Never synced"));
            assert!(initial_html.contains("status-idle"));
            assert!(initial_html.contains("Idle"));

            // Verify event dispatcher integration: dispatching Sync Now invokes callback
            driver.dispatch_sync_click();
            assert_eq!(
                driver.sync_click_count.get(),
                1,
                "Sync click must dispatch on_sync_now callback"
            );

            // Execute sync with failure outcome and verify state mutation propagation
            let success = driver
                .trigger_sync_with(|| async {
                    CatalogSyncResult::Success(
                        SyncResponse {
                            status: "ok".into(),
                            outcome: SyncOutcome::Failed("Provider API timeout".into()),
                        },
                        CatalogStatusResponse {
                            total_shows: 350,
                            last_synced_at: Some("2026-09-18T14:30:00Z".into()),
                            sync_metadata: None,
                            stats: Default::default(),
                            is_syncing: false,
                        },
                    )
                })
                .await;

            assert!(success);
            assert_eq!(driver.sync_click_count.get(), 2);
            assert_eq!(driver.total_shows.get(), 350);
            assert_eq!(
                driver.last_synced_at.get(),
                Some("2026-09-18T14:30:00Z".to_string())
            );
            assert_eq!(driver.sync_outcome.get(), Some("failed".to_string()));

            // Verify reactive UI update reflects mutated state
            let updated_html = driver.render();
            assert!(updated_html.contains("350 shows"));
            assert!(updated_html.contains("2026-09-18 14:30:00 UTC"));
            assert!(updated_html.contains("catalog-sync-badge status-failed"));
            assert!(updated_html.contains("Failed"));
            assert!(updated_html.contains("btn-sync-now"));

            // Verify reactive loading state mutation propagation
            driver.is_syncing.set(true);
            let loading_html = driver.render();
            assert!(loading_html.contains("disabled"));
            assert!(loading_html.contains("Syncing..."));

            driver.is_syncing.set(false);
            let restored_html = driver.render();
            assert!(!restored_html.contains("disabled"));
            assert!(restored_html.contains("Sync Now"));
        })
        .await;
}
