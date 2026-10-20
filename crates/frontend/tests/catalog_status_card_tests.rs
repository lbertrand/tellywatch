#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::settings::catalog_status::{
    execute_catalog_sync, format_catalog_count, format_episodes_progress, format_images_cached,
    format_last_synced, format_metadata_progress, format_sync_outcome_badge,
    handle_sync_click_action, poll_catalog_status_tick, start_catalog_polling,
    update_catalog_signals_from_status, update_catalog_signals_full, CatalogStatusCard,
    CatalogStatusCardProps, CatalogSyncResult,
};
use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, CatalogSyncMetadata, SyncOutcome, SyncResponse};

/// Interactive driver simulating user actions and verifying event wiring for CatalogStatusCard.
pub struct CatalogStatusInteractiveDriver {
    pub total_shows: RwSignal<u64>,
    pub detailed_shows: RwSignal<u64>,
    pub last_synced_at: RwSignal<Option<String>>,
    pub sync_outcome: RwSignal<Option<String>>,
    pub is_syncing: RwSignal<bool>,
    pub sync_error: RwSignal<Option<String>>,
    pub cached_images: RwSignal<u64>,
    pub total_images: RwSignal<u64>,
    pub shows_with_episodes: RwSignal<u64>,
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
        let detailed_shows = RwSignal::new(0);
        let last_synced_at = RwSignal::new(initial_last_synced);
        let sync_outcome = RwSignal::new(initial_outcome);
        let is_syncing = RwSignal::new(false);
        let sync_error = RwSignal::new(None::<String>);
        let cached_images = RwSignal::new(0);
        let total_images = RwSignal::new(0);
        let shows_with_episodes = RwSignal::new(0);
        let sync_click_count = RwSignal::new(0);
        let on_sync_now = Callback::new(move |()| {
            sync_click_count.update(|c| *c += 1);
        });

        Self {
            total_shows,
            detailed_shows,
            last_synced_at,
            sync_outcome,
            is_syncing,
            sync_error,
            cached_images,
            total_images,
            shows_with_episodes,
            sync_click_count,
            on_sync_now,
        }
    }

    pub fn render(&self) -> String {
        CatalogStatusCard(CatalogStatusCardProps {
            initial_total_shows: None,
            initial_detailed_shows: None,
            initial_last_synced_at: None,
            initial_outcome: None,
            initial_cached_images: None,
            initial_total_images: None,
            initial_shows_with_episodes: None,
            is_syncing: Some(self.is_syncing),
            total_shows: Some(self.total_shows),
            detailed_shows: Some(self.detailed_shows),
            last_synced_at: Some(self.last_synced_at),
            sync_outcome: Some(self.sync_outcome),
            sync_error: Some(self.sync_error),
            cached_images: Some(self.cached_images),
            total_images: Some(self.total_images),
            shows_with_episodes: Some(self.shows_with_episodes),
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

    pub async fn dispatch_poll_tick<F, Fut>(&self, fetch_status: F) -> bool
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<CatalogStatusResponse, String>>,
    {
        poll_catalog_status_tick(
            self.is_syncing,
            self.total_shows,
            self.last_synced_at,
            self.sync_outcome,
            fetch_status,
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
                initial_detailed_shows: None,
                initial_last_synced_at: None,
                initial_outcome: None,
                initial_cached_images: None,
                initial_total_images: None,
                is_syncing: None,
                total_shows: None,
                detailed_shows: None,
                last_synced_at: None,
                sync_outcome: None,
                sync_error: None,
                cached_images: None,
                total_images: None,
                initial_shows_with_episodes: None,
                shows_with_episodes: None,
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("catalog-status-card"));
            assert!(html.contains("Catalog Status"));
            assert!(html.contains("0 shows"));
            assert!(html.contains("Metadata Enriched"));
            assert!(html.contains("0 enriched"));
            assert!(html.contains("Images Cached"));
            assert!(html.contains("0 cached"));
            assert!(html.contains("Episodes &amp; Seasons"));
            assert!(html.contains("0 fetched"));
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
            let detailed_shows = RwSignal::new(800);
            let last_synced_at = RwSignal::new(Some("2026-09-19T20:00:00Z".to_string()));
            let sync_outcome = RwSignal::new(Some("success".to_string()));
            let is_syncing = RwSignal::new(false);
            let sync_error = RwSignal::new(None::<String>);
            let cached_images = RwSignal::new(1886);
            let total_images = RwSignal::new(3964);
            let shows_with_episodes = RwSignal::new(625);

            let html = CatalogStatusCard(CatalogStatusCardProps {
                initial_total_shows: Some(1250),
                initial_detailed_shows: Some(800),
                initial_last_synced_at: Some("2026-09-19T20:00:00Z".to_string()),
                initial_outcome: Some("success".to_string()),
                initial_cached_images: Some(1886),
                initial_total_images: Some(3964),
                initial_shows_with_episodes: Some(625),
                is_syncing: Some(is_syncing),
                total_shows: Some(total_shows),
                detailed_shows: Some(detailed_shows),
                last_synced_at: Some(last_synced_at),
                sync_outcome: Some(sync_outcome),
                sync_error: Some(sync_error),
                cached_images: Some(cached_images),
                total_images: Some(total_images),
                shows_with_episodes: Some(shows_with_episodes),
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("1,250 shows"));
            assert!(html.contains("Metadata Enriched"));
            assert!(html.contains("800 / 1,250 (64%)"));
            assert!(html.contains("Images Cached"));
            assert!(html.contains("1,886 / 3,964 (48%)"));
            assert!(html.contains("Episodes &amp; Seasons"));
            assert!(html.contains("625 / 1,250 (50%)"));
            assert!(html.contains("2026-09-19 20:00:00 UTC"));
            assert!(html.contains("status-success"));
            assert!(html.contains("Synced"));
        })
        .await;
}

#[tokio::test]
async fn renders_catalog_status_card_episodes_progress_50_percent_bdd_scenario() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // GIVEN the Settings modal is opened WHEN catalog status loads with 50 out of 100 shows having episodes
            let total_shows = RwSignal::new(100);
            let shows_with_episodes = RwSignal::new(50);

            let html = CatalogStatusCard(CatalogStatusCardProps {
                initial_total_shows: Some(100),
                initial_detailed_shows: None,
                initial_last_synced_at: None,
                initial_outcome: None,
                initial_cached_images: None,
                initial_total_images: None,
                initial_shows_with_episodes: Some(50),
                is_syncing: None,
                total_shows: Some(total_shows),
                detailed_shows: None,
                last_synced_at: None,
                sync_outcome: None,
                sync_error: None,
                cached_images: None,
                total_images: None,
                shows_with_episodes: Some(shows_with_episodes),
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            // THEN the "Episodes & Seasons" progress bar SHALL display 50% completion
            assert!(html.contains("Episodes &amp; Seasons"));
            assert!(html.contains("catalog-stat-episodes"));
            assert!(html.contains("50 / 100 (50%)"));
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
                initial_detailed_shows: None,
                initial_last_synced_at: None,
                initial_outcome: None,
                initial_cached_images: None,
                initial_total_images: None,
                initial_shows_with_episodes: None,
                is_syncing: Some(is_syncing),
                total_shows: None,
                detailed_shows: None,
                last_synced_at: None,
                sync_outcome: None,
                sync_error: None,
                cached_images: None,
                total_images: None,
                shows_with_episodes: None,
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
                initial_detailed_shows: None,
                initial_last_synced_at: None,
                initial_outcome: None,
                initial_cached_images: None,
                initial_total_images: None,
                initial_shows_with_episodes: None,
                is_syncing: None,
                total_shows: None,
                detailed_shows: None,
                last_synced_at: None,
                sync_outcome: None,
                sync_error: Some(sync_error),
                cached_images: None,
                total_images: None,
                shows_with_episodes: None,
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
                    pending_updates: 0,
                    worker_lanes: Vec::new(),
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
                            pending_updates: 0,
                            worker_lanes: Vec::new(),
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

#[tokio::test]
async fn test_execute_catalog_sync_conflict_flow_maintains_syncing_state_without_error() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let is_syncing = RwSignal::new(false);
    let total_shows = RwSignal::new(100);
    let last_synced_at = RwSignal::new(Some("2026-09-18T10:00:00Z".into()));
    let sync_outcome = RwSignal::new(Some("success".into()));
    let sync_error = RwSignal::new(None::<String>);

    // Conflict indicates another background sync is actively running
    let success = execute_catalog_sync(
        is_syncing,
        total_shows,
        last_synced_at,
        sync_outcome,
        sync_error,
        || async {
            CatalogSyncResult::Conflict(CatalogStatusResponse {
                total_shows: 100,
                last_synced_at: Some("2026-09-18T10:00:00Z".into()),
                sync_metadata: None,
                stats: Default::default(),
                is_syncing: true,
                pending_updates: 0,
                worker_lanes: Vec::new(),
            })
        },
    )
    .await;

    // Graceful conflict handling: does not error out, sets is_syncing=true, no error alert
    assert!(success);
    assert!(
        is_syncing.get(),
        "is_syncing must remain true on 409 Conflict"
    );
    assert_eq!(
        sync_error.get(),
        None,
        "sync_error must be None on conflict"
    );
    assert_eq!(total_shows.get(), 100);
}

#[tokio::test]
async fn bdd_active_background_sync_disables_button_with_spinner_and_syncing_label() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // GIVEN an active background synchronization
            let driver = CatalogStatusInteractiveDriver::new(
                1200,
                Some("2026-09-20T08:00:00Z".into()),
                Some("success".into()),
            );
            driver.is_syncing.set(true);

            // WHEN the user opens the Settings modal (renders CatalogStatusCard)
            let html = driver.render();

            // THEN the "Sync Now" button SHALL be disabled with a spinner and "Syncing..." label
            assert!(
                html.contains("btn-sync-now"),
                "Card must contain sync button"
            );
            assert!(
                html.contains("disabled"),
                "Sync Now button must be disabled while is_syncing is true"
            );
            assert!(
                html.contains("sync-loading"),
                "Sync Now button must render sync-loading container"
            );
            assert!(
                html.contains("spinner"),
                "Sync Now button must render loading spinner"
            );
            assert!(
                html.contains("Syncing..."),
                "Sync Now button must display 'Syncing...' label"
            );
            assert!(
                !html.contains("catalog-sync-error"),
                "No sync error should be displayed during active synchronization"
            );
        })
        .await;
}

#[tokio::test]
async fn bdd_active_sync_polling_updates_stats_and_reenables_button_on_completion() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // GIVEN the Settings modal is open with an active sync
            let driver = CatalogStatusInteractiveDriver::new(100, None, None);
            driver.is_syncing.set(true);

            let initial_html = driver.render();
            assert!(initial_html.contains("100 shows"));
            assert!(initial_html.contains("Syncing..."));
            assert!(initial_html.contains("disabled"));

            // WHEN the background sync finishes and polling ticks the status endpoint
            let finished = driver
                .dispatch_poll_tick(|| async {
                    Ok(CatalogStatusResponse {
                        total_shows: 2450,
                        last_synced_at: Some("2026-09-20T10:15:00Z".into()),
                        sync_metadata: Some(CatalogSyncMetadata {
                            last_synced_at: "2026-09-20T10:15:00Z".into(),
                            outcome: SyncOutcome::Success,
                            total_synced: 2450,
                        }),
                        stats: Default::default(),
                        is_syncing: false,
                        pending_updates: 0,
                        worker_lanes: Vec::new(),
                    })
                })
                .await;

            // THEN the frontend polling SHALL update the total show count, refresh the outcome badge, and re-enable the button
            assert!(
                finished,
                "Polling tick must report completion when is_syncing is false"
            );
            assert!(
                !driver.is_syncing.get(),
                "is_syncing must transition to false"
            );
            assert_eq!(driver.total_shows.get(), 2450);
            assert_eq!(
                driver.last_synced_at.get(),
                Some("2026-09-20T10:15:00Z".to_string())
            );
            assert_eq!(driver.sync_outcome.get(), Some("success".to_string()));

            let completed_html = driver.render();
            assert!(completed_html.contains("2,450 shows"));
            assert!(completed_html.contains("2026-09-20 10:15:00 UTC"));
            assert!(completed_html.contains("catalog-sync-badge status-success"));
            assert!(completed_html.contains("Synced"));
            assert!(
                !completed_html.contains("disabled"),
                "Sync Now button must be re-enabled after sync completion"
            );
            assert!(completed_html.contains("Sync Now"));
        })
        .await;
}

#[tokio::test]
async fn bdd_manual_sync_trigger_conflict_maintains_syncing_and_recovers_via_polling() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // GIVEN an idle catalog status card
            let driver = CatalogStatusInteractiveDriver::new(
                500,
                Some("2026-09-19T12:00:00Z".into()),
                Some("success".into()),
            );

            // WHEN user clicks "Sync Now" but server responds with HTTP 409 Conflict
            let success = driver
                .trigger_sync_with(|| async {
                    CatalogSyncResult::Conflict(CatalogStatusResponse {
                        total_shows: 500,
                        last_synced_at: Some("2026-09-19T12:00:00Z".into()),
                        sync_metadata: None,
                        stats: Default::default(),
                        is_syncing: true,
                        pending_updates: 0,
                        worker_lanes: Vec::new(),
                    })
                })
                .await;

            // THEN conflict is handled gracefully: returns true, keeps is_syncing=true, no error alert
            assert!(success);
            assert!(driver.is_syncing.get());
            assert_eq!(driver.sync_error.get(), None);

            let conflict_html = driver.render();
            assert!(conflict_html.contains("disabled"));
            assert!(conflict_html.contains("Syncing..."));
            assert!(!conflict_html.contains("catalog-sync-error"));

            // AND subsequent polling detects sync completion
            let finished = driver
                .dispatch_poll_tick(|| async {
                    Ok(CatalogStatusResponse {
                        total_shows: 1800,
                        last_synced_at: Some("2026-09-20T12:05:00Z".into()),
                        sync_metadata: Some(CatalogSyncMetadata {
                            last_synced_at: "2026-09-20T12:05:00Z".into(),
                            outcome: SyncOutcome::Success,
                            total_synced: 1800,
                        }),
                        stats: Default::default(),
                        is_syncing: false,
                        pending_updates: 0,
                        worker_lanes: Vec::new(),
                    })
                })
                .await;

            assert!(finished);
            assert!(!driver.is_syncing.get());
            assert_eq!(driver.total_shows.get(), 1800);

            let restored_html = driver.render();
            assert!(restored_html.contains("1,800 shows"));
            assert!(!restored_html.contains("disabled"));
            assert!(restored_html.contains("Sync Now"));
        })
        .await;
}

#[tokio::test]
async fn bdd_polling_multiple_ticks_until_sync_finishes() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let is_syncing = RwSignal::new(true);
    let total_shows = RwSignal::new(0);
    let last_synced_at = RwSignal::new(None::<String>);
    let sync_outcome = RwSignal::new(None::<String>);

    // Tick 1: Still syncing (50 shows processed)
    let tick1_done = poll_catalog_status_tick(
        is_syncing,
        total_shows,
        last_synced_at,
        sync_outcome,
        || async {
            Ok(CatalogStatusResponse {
                total_shows: 50,
                last_synced_at: None,
                sync_metadata: None,
                stats: Default::default(),
                is_syncing: true,
                pending_updates: 0,
                worker_lanes: Vec::new(),
            })
        },
    )
    .await;
    assert!(!tick1_done);
    assert!(is_syncing.get());
    assert_eq!(total_shows.get(), 50);

    // Tick 2: Still syncing (150 shows processed)
    let tick2_done = poll_catalog_status_tick(
        is_syncing,
        total_shows,
        last_synced_at,
        sync_outcome,
        || async {
            Ok(CatalogStatusResponse {
                total_shows: 150,
                last_synced_at: None,
                sync_metadata: None,
                stats: Default::default(),
                is_syncing: true,
                pending_updates: 0,
                worker_lanes: Vec::new(),
            })
        },
    )
    .await;
    assert!(!tick2_done);
    assert!(is_syncing.get());
    assert_eq!(total_shows.get(), 150);

    // Tick 3: Synchronization finished (500 shows total)
    let tick3_done = poll_catalog_status_tick(
        is_syncing,
        total_shows,
        last_synced_at,
        sync_outcome,
        || async {
            Ok(CatalogStatusResponse {
                total_shows: 500,
                last_synced_at: Some("2026-09-20T14:00:00Z".into()),
                sync_metadata: Some(CatalogSyncMetadata {
                    last_synced_at: "2026-09-20T14:00:00Z".into(),
                    outcome: SyncOutcome::Success,
                    total_synced: 500,
                }),
                stats: Default::default(),
                is_syncing: false,
                pending_updates: 0,
                worker_lanes: Vec::new(),
            })
        },
    )
    .await;
    assert!(tick3_done);
    assert!(!is_syncing.get());
    assert_eq!(total_shows.get(), 500);
    assert_eq!(
        last_synced_at.get(),
        Some("2026-09-20T14:00:00Z".to_string())
    );
    assert_eq!(sync_outcome.get(), Some("success".to_string()));
}

#[tokio::test]
async fn bdd_polling_with_failed_outcome_updates_badge_to_failed_and_reenables_button() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = CatalogStatusInteractiveDriver::new(100, None, None);
            driver.is_syncing.set(true);

            let finished = driver
                .dispatch_poll_tick(|| async {
                    Ok(CatalogStatusResponse {
                        total_shows: 100,
                        last_synced_at: Some("2026-09-20T15:00:00Z".into()),
                        sync_metadata: Some(CatalogSyncMetadata {
                            last_synced_at: "2026-09-20T15:00:00Z".into(),
                            outcome: SyncOutcome::Failed("TMDB API 500 error".into()),
                            total_synced: 0,
                        }),
                        stats: Default::default(),
                        is_syncing: false,
                        pending_updates: 0,
                        worker_lanes: Vec::new(),
                    })
                })
                .await;

            assert!(finished);
            assert!(!driver.is_syncing.get());
            assert_eq!(driver.sync_outcome.get(), Some("failed".to_string()));

            let html = driver.render();
            assert!(html.contains("status-failed"));
            assert!(html.contains("Failed"));
            assert!(!html.contains("disabled"));
            assert!(html.contains("Sync Now"));
        })
        .await;
}

#[test]
fn test_update_catalog_signals_from_status_all_variants() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let total_shows = RwSignal::new(0);
    let last_synced_at = RwSignal::new(None::<String>);
    let sync_outcome = RwSignal::new(None::<String>);
    let is_syncing = RwSignal::new(false);

    // Variant 1: Success outcome
    let status_success = CatalogStatusResponse {
        total_shows: 1200,
        last_synced_at: Some("2026-09-21T10:00:00Z".into()),
        sync_metadata: Some(CatalogSyncMetadata {
            last_synced_at: "2026-09-21T10:00:00Z".into(),
            outcome: SyncOutcome::Success,
            total_synced: 1200,
        }),
        stats: Default::default(),
        is_syncing: true,
        pending_updates: 0,
        worker_lanes: Vec::new(),
    };
    update_catalog_signals_from_status(
        &status_success,
        total_shows,
        last_synced_at,
        sync_outcome,
        is_syncing,
    );
    assert_eq!(total_shows.get(), 1200);
    assert_eq!(
        last_synced_at.get(),
        Some("2026-09-21T10:00:00Z".to_string())
    );
    assert_eq!(sync_outcome.get(), Some("success".to_string()));
    assert!(is_syncing.get());

    // Variant 2: PartialFailure outcome
    let status_partial = CatalogStatusResponse {
        total_shows: 1100,
        last_synced_at: Some("2026-09-21T11:00:00Z".into()),
        sync_metadata: Some(CatalogSyncMetadata {
            last_synced_at: "2026-09-21T11:00:00Z".into(),
            outcome: SyncOutcome::PartialFailure("10 shows skipped".into()),
            total_synced: 1100,
        }),
        stats: Default::default(),
        is_syncing: false,
        pending_updates: 0,
        worker_lanes: Vec::new(),
    };
    update_catalog_signals_from_status(
        &status_partial,
        total_shows,
        last_synced_at,
        sync_outcome,
        is_syncing,
    );
    assert_eq!(total_shows.get(), 1100);
    assert_eq!(sync_outcome.get(), Some("partial_failure".to_string()));
    assert!(!is_syncing.get());

    // Variant 3: Failed outcome
    let status_failed = CatalogStatusResponse {
        total_shows: 900,
        last_synced_at: Some("2026-09-21T12:00:00Z".into()),
        sync_metadata: Some(CatalogSyncMetadata {
            last_synced_at: "2026-09-21T12:00:00Z".into(),
            outcome: SyncOutcome::Failed("disk write error".into()),
            total_synced: 0,
        }),
        stats: Default::default(),
        is_syncing: false,
        pending_updates: 0,
        worker_lanes: Vec::new(),
    };
    update_catalog_signals_from_status(
        &status_failed,
        total_shows,
        last_synced_at,
        sync_outcome,
        is_syncing,
    );
    assert_eq!(total_shows.get(), 900);
    assert_eq!(sync_outcome.get(), Some("failed".to_string()));

    // Variant 4: None metadata
    let status_none = CatalogStatusResponse {
        total_shows: 0,
        last_synced_at: None,
        sync_metadata: None,
        stats: Default::default(),
        is_syncing: false,
        pending_updates: 0,
        worker_lanes: Vec::new(),
    };
    update_catalog_signals_from_status(
        &status_none,
        total_shows,
        last_synced_at,
        sync_outcome,
        is_syncing,
    );
    assert_eq!(total_shows.get(), 0);
    assert_eq!(last_synced_at.get(), None);
}

#[tokio::test]
async fn test_poll_catalog_status_tick_error_branch() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let is_syncing = RwSignal::new(true);
    let total_shows = RwSignal::new(50);
    let last_synced_at = RwSignal::new(None::<String>);
    let sync_outcome = RwSignal::new(None::<String>);
    let sync_error = RwSignal::new(None::<String>);

    let finished = poll_catalog_status_tick(
        is_syncing,
        total_shows,
        last_synced_at,
        sync_outcome,
        || async { Err("Transient network timeout".to_string()) },
    )
    .await;

    assert!(!finished);
    assert!(is_syncing.get());
    assert_eq!(total_shows.get(), 50);

    // Call start_catalog_polling stub on non-wasm32
    start_catalog_polling(
        is_syncing,
        total_shows,
        last_synced_at,
        sync_outcome,
        sync_error,
    );
}

#[test]
fn test_format_images_cached() {
    assert_eq!(format_images_cached(0, 0), "0 cached");
    assert_eq!(format_images_cached(15, 0), "15 cached");
    assert_eq!(format_images_cached(1250, 0), "1,250 cached");
    assert_eq!(format_images_cached(1886, 3964), "1,886 / 3,964 (48%)");
    assert_eq!(format_images_cached(500, 1000), "500 / 1,000 (50%)");
    assert_eq!(
        format_images_cached(1000000, 2000000),
        "1,000,000 / 2,000,000 (50%)"
    );
}

#[test]
fn test_format_metadata_progress() {
    assert_eq!(format_metadata_progress(0, 0), "0 enriched");
    assert_eq!(
        format_metadata_progress(12800, 232755),
        "12,800 / 232,755 (5%)"
    );
    assert_eq!(
        format_metadata_progress(232755, 232755),
        "232,755 / 232,755 (100%)"
    );
}

#[test]
fn test_format_episodes_progress() {
    assert_eq!(format_episodes_progress(0, 0), "0 fetched");
    assert_eq!(format_episodes_progress(50, 100), "50 / 100 (50%)");
    assert_eq!(
        format_episodes_progress(232755, 232755),
        "232,755 / 232,755 (100%)"
    );
}

#[test]
fn test_update_catalog_signals_full() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let total_shows = RwSignal::new(0);
    let detailed_shows = RwSignal::new(0);
    let last_synced_at = RwSignal::new(None::<String>);
    let sync_outcome = RwSignal::new(None::<String>);
    let is_syncing = RwSignal::new(false);
    let cached_images = RwSignal::new(0);
    let total_images = RwSignal::new(0);
    let shows_with_episodes = RwSignal::new(0);

    let status = CatalogStatusResponse {
        total_shows: 232755,
        last_synced_at: Some("2026-09-30T20:00:00Z".to_string()),
        sync_metadata: Some(CatalogSyncMetadata {
            outcome: SyncOutcome::Success,
            last_synced_at: "2026-09-30T20:00:00Z".to_string(),
            total_synced: 42,
        }),
        stats: shared::models::CatalogStats {
            total_shows: 232755,
            detailed_shows: 12800,
            last_synced_at: Some("2026-09-30T20:00:00Z".to_string()),
            cached_images: 1886,
            total_images: 232755,
            shows_with_episodes: 9540,
            pending_updates: 0,
        },
        is_syncing: true,
        pending_updates: 0,
        worker_lanes: Vec::new(),
    };

    update_catalog_signals_full(
        &status,
        total_shows,
        detailed_shows,
        last_synced_at,
        sync_outcome,
        is_syncing,
        cached_images,
        total_images,
        shows_with_episodes,
    );

    assert_eq!(total_shows.get(), 232755);
    assert_eq!(detailed_shows.get(), 12800);
    assert_eq!(
        last_synced_at.get().as_deref(),
        Some("2026-09-30T20:00:00Z")
    );
    assert_eq!(sync_outcome.get().as_deref(), Some("success"));
    assert!(is_syncing.get());
    assert_eq!(cached_images.get(), 1886);
    assert_eq!(total_images.get(), 232755);
    assert_eq!(shows_with_episodes.get(), 9540);
}

#[test]
fn test_calculate_catalog_completion_percentage() {
    use frontend::components::settings::catalog_status::calculate_catalog_completion_percentage;
    assert_eq!(calculate_catalog_completion_percentage(0, 0), 0.0);
    assert_eq!(calculate_catalog_completion_percentage(50, 100), 50.0);
    assert_eq!(calculate_catalog_completion_percentage(100, 100), 100.0);
    assert_eq!(calculate_catalog_completion_percentage(120, 100), 100.0);
}

#[tokio::test]
async fn bdd_given_catalog_status_with_unavailable_shows_when_settings_renders_then_single_progress_bar_reaches_100_percent(
) {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // GIVEN catalog status with unavailable shows
            // (where unavailable shows are accounted for in detailed_shows per storage engine)
            let total_shows = RwSignal::new(100);
            let detailed_shows = RwSignal::new(100);

            // WHEN settings status renders
            let html = CatalogStatusCard(CatalogStatusCardProps {
                initial_total_shows: Some(100),
                initial_detailed_shows: Some(100),
                initial_last_synced_at: None,
                initial_outcome: None,
                initial_cached_images: None,
                initial_total_images: None,
                initial_shows_with_episodes: None,
                is_syncing: None,
                total_shows: Some(total_shows),
                detailed_shows: Some(detailed_shows),
                last_synced_at: None,
                sync_outcome: None,
                sync_error: None,
                cached_images: None,
                total_images: None,
                shows_with_episodes: None,
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            // THEN a single unified progress bar reaching 100% SHALL be displayed
            assert!(
                html.contains("single-progress-bar"),
                "Settings catalog status must render single unified progress bar"
            );
            assert!(
                html.contains("role=\"progressbar\""),
                "Progress bar must have accessible role progressbar"
            );
            assert!(
                html.contains("aria-valuenow=\"100\""),
                "Progress bar aria-valuenow must reach 100"
            );
            assert!(
                html.contains("width: 100.0%;"),
                "Progress bar fill width must reach 100.0%"
            );
            assert!(
                html.contains("100%"),
                "Progress percentage label must display 100%"
            );
        })
        .await;
}
