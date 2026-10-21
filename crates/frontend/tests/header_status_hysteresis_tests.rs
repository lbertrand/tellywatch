#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::header::status::{
    compute_lane_views, compute_status_dot_class_with_latch, HeaderStatusIndicator,
    HeaderStatusIndicatorProps, HeaderStatusInteractiveDriver, StatusHysteresisLatch,
};
use leptos::prelude::*;
use shared::models::{
    CatalogStats, CatalogStatusResponse, DbStatus, HealthResponse, HealthStatus, WorkerLaneStatus,
};

#[test]
fn test_status_hysteresis_latch_transitions_and_debounce() {
    let mut latch = StatusHysteresisLatch::with_initial(3, true);
    assert!(latch.is_connected());
    assert_eq!(latch.consecutive_failures(), 0);

    // Poll 1 drops (1st transient failure)
    let connected = latch.record_poll(false);
    assert!(connected, "Dot must remain connected on first dropped poll");
    assert_eq!(latch.consecutive_failures(), 1);
    assert!(latch.is_connected());

    // Poll 2 drops (2nd transient failure)
    let connected = latch.record_poll(false);
    assert!(
        connected,
        "Dot must remain connected on second dropped poll"
    );
    assert_eq!(latch.consecutive_failures(), 2);
    assert!(latch.is_connected());

    // Poll 3 drops (3rd failure: threshold reached)
    let connected = latch.record_poll(false);
    assert!(
        !connected,
        "Dot must latch to error on 3 consecutive failures"
    );
    assert_eq!(latch.consecutive_failures(), 3);
    assert!(!latch.is_connected());

    // Poll 4 succeeds: immediate recovery
    let connected = latch.record_poll(true);
    assert!(
        connected,
        "Dot must immediately recover to connected on success"
    );
    assert_eq!(latch.consecutive_failures(), 0);
    assert!(latch.is_connected());
}

#[test]
fn test_compute_status_dot_class_with_latch_prevents_flicker() {
    let healthy = HealthResponse {
        status: HealthStatus::Ok,
        database: DbStatus::Connected,
        version: "0.1.0".into(),
        uptime_seconds: 100,
    };
    let mut latch = StatusHysteresisLatch::with_initial(3, true);

    // With healthy response
    assert_eq!(
        compute_status_dot_class_with_latch(Some(&healthy), None, false, Some(&latch)),
        "dot-connected"
    );

    // Dropped poll 1: health is None, but latch has not reached 3 failures
    latch.record_poll(false);
    assert_eq!(
        compute_status_dot_class_with_latch(None, None, false, Some(&latch)),
        "dot-connected",
        "Dropped poll 1 must not flicker to dot-error"
    );

    // Dropped poll 2: still connected
    latch.record_poll(false);
    assert_eq!(
        compute_status_dot_class_with_latch(None, None, false, Some(&latch)),
        "dot-connected",
        "Dropped poll 2 must not flicker to dot-error"
    );

    // Dropped poll 3: 3 consecutive failures reached
    latch.record_poll(false);
    assert_eq!(
        compute_status_dot_class_with_latch(None, None, false, Some(&latch)),
        "dot-error",
        "Threshold of 3 failures must latch to dot-error"
    );
}

#[tokio::test]
async fn bdd_given_single_dropped_poll_when_header_updates_then_dot_remains_connected() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = HeaderStatusInteractiveDriver::new(true);
            let initial_html = driver.render();
            assert!(initial_html.contains("dot-connected"));

            // GIVEN a single dropped poll
            // WHEN header status is updated
            driver.dispatch_poll(None, None);

            // THEN the dot status SHALL remain connected without flickering red
            assert_eq!(
                driver.dot_class.get(),
                "dot-connected",
                "Dot status must remain connected on single dropped poll"
            );
            assert_ne!(
                driver.ratio_text.get(),
                "Offline",
                "Ratio text must not flicker to Offline on transient failure"
            );

            let updated_html = driver.render();
            assert!(
                updated_html.contains("dot-connected"),
                "Rendered dot must maintain dot-connected class"
            );
            assert!(
                !updated_html.contains("dot-error"),
                "Rendered dot must not contain dot-error"
            );
        })
        .await;
}

#[tokio::test]
async fn bdd_given_pending_delta_updates_when_header_renders_then_displays_updating_badge_with_100_percent_baseline(
) {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let healthy = HealthResponse {
                status: HealthStatus::Ok,
                database: DbStatus::Connected,
                version: "0.1.0".into(),
                uptime_seconds: 500,
            };

            let catalog = CatalogStatusResponse {
                total_shows: 100,
                last_synced_at: Some("2026-10-18T20:00:00Z".into()),
                sync_metadata: None,
                stats: CatalogStats {
                    total_shows: 100,
                    detailed_shows: 100, // 100% baseline completion
                    last_synced_at: Some("2026-10-18T20:00:00Z".into()),
                    cached_images: 100,
                    total_images: 100,
                    shows_with_episodes: 100,
                    pending_updates: 5,
                },
                is_syncing: false,
                pending_updates: 5,
                worker_lanes: Vec::new(),
            };

            // GIVEN pending delta updates (5 shows)
            // WHEN the header status renders
            let html = HeaderStatusIndicator(HeaderStatusIndicatorProps {
                initial_health: Some(healthy),
                initial_catalog: Some(catalog),
                catalog: None,
                card_open: None,
                latch: None,
                dot_class: None,
                ratio_text: None,
                tooltip_text: None,
                pending_updates: None,
            })
            .into_view()
            .to_html();

            // THEN it SHALL display a transient updating badge while maintaining 100% completion baseline
            assert!(
                html.contains("Updating (5 shows)..."),
                "Header status must display 'Updating (5 shows)...' badge"
            );
            assert!(
                html.contains("status-updating-badge") || html.contains("updating-badge"),
                "Header status must render updating badge container"
            );
            assert!(
                html.contains("100.0%"),
                "Completion baseline must maintain 100% and not decrement detailed shows"
            );
        })
        .await;
}

fn lane_catalog() -> CatalogStatusResponse {
    CatalogStatusResponse {
        total_shows: 100,
        last_synced_at: Some("2026-10-18T20:00:00Z".into()),
        sync_metadata: None,
        stats: CatalogStats {
            total_shows: 100,
            detailed_shows: 42,
            last_synced_at: Some("2026-10-18T20:00:00Z".into()),
            cached_images: 10,
            total_images: 50,
            shows_with_episodes: 100,
            pending_updates: 0,
        },
        is_syncing: true,
        pending_updates: 0,
        worker_lanes: vec![
            WorkerLaneStatus {
                name: "Metadata".into(),
                state: "working".into(),
                processed_count: 42,
                error_count: 0,
                is_throttled: false,
            },
            WorkerLaneStatus {
                name: "Images".into(),
                state: "idle".into(),
                processed_count: 10,
                error_count: 3,
                is_throttled: false,
            },
            WorkerLaneStatus {
                name: "Episodes".into(),
                state: "idle".into(),
                processed_count: 100,
                error_count: 0,
                is_throttled: false,
            },
        ],
    }
}

fn healthy() -> HealthResponse {
    HealthResponse {
        status: HealthStatus::Ok,
        database: DbStatus::Connected,
        version: "0.1.0".into(),
        uptime_seconds: 5,
    }
}

#[test]
fn compute_lane_views_maps_worker_state_to_per_lane_dots_and_percentages() {
    let catalog = lane_catalog();
    let lanes = compute_lane_views("dot-connected", Some(&catalog));
    let names: Vec<&str> = lanes.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Metadata", "Images", "Episodes"]);
    assert_eq!(lanes[0].dot_class, "dot-syncing");
    assert_eq!(
        lanes[1].dot_class, "dot-degraded",
        "errors degrade the lane"
    );
    assert_eq!(lanes[2].dot_class, "dot-connected");
    assert_eq!(lanes[0].percent, 42.0);
    assert_eq!(lanes[1].percent, 20.0);
    assert_eq!(lanes[2].percent, 100.0);
    assert_eq!(lanes[0].pending, 58);
    assert_eq!(lanes[1].pending, 40);
    assert_eq!(lanes[2].pending, 0);
}

#[test]
fn compute_lane_views_offline_forces_all_dots_to_disconnected() {
    let catalog = lane_catalog();
    for lanes in [
        compute_lane_views("dot-error", Some(&catalog)),
        compute_lane_views("dot-error", None),
    ] {
        assert!(lanes.iter().all(|l| l.dot_class == "dot-error"));
    }
}

#[tokio::test]
async fn bdd_given_header_when_rendered_then_three_lane_dots_are_shown_without_card() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let driver = HeaderStatusInteractiveDriver::new(true);
            driver.dispatch_poll(Some(&healthy()), Some(&lane_catalog()));
            let html = driver.render();
            assert_eq!(html.matches("data-lane=").count(), 3);
            for lane in ["Metadata", "Images", "Episodes"] {
                assert!(html.contains(&format!("data-lane=\"{lane}\"")));
            }
            assert!(html.contains("dot-syncing"));
            assert!(html.contains("dot-degraded"));
            assert!(!html.contains("telemetry-card"), "card hidden until hover");
        })
        .await;
}

#[tokio::test]
async fn bdd_given_sync_when_user_hovers_then_telemetry_card_reveals_lane_details_and_hides_on_leave(
) {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let driver = HeaderStatusInteractiveDriver::new(true);
            driver.dispatch_poll(Some(&healthy()), Some(&lane_catalog()));

            driver.hover();
            let html = driver.render();
            assert!(html.contains("telemetry-card"));
            assert!(html.contains("role=\"tooltip\""));
            assert!(html.contains("42.0%"));
            assert!(html.contains("20.0%"));
            assert!(html.contains("58 pending"));
            assert!(html.contains("working"));
            assert!(html.contains("Last sync"));

            driver.unhover();
            assert!(!driver.render().contains("telemetry-card"));
        })
        .await;
}

#[tokio::test]
async fn bdd_given_backend_offline_when_polls_exhaust_latch_then_all_three_dots_disconnected() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let driver = HeaderStatusInteractiveDriver::new(true);
            driver.dispatch_poll(Some(&healthy()), Some(&lane_catalog()));
            for _ in 0..3 {
                driver.dispatch_poll(None, None);
            }
            let html = driver.render();
            assert_eq!(html.matches("data-lane=").count(), 3);
            assert_eq!(html.matches("dot-error").count(), 3);
            assert!(!html.contains("dot-syncing"));
        })
        .await;
}
