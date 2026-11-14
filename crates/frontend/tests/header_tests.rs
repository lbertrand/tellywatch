#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::header::status::{
    compute_pipeline_views, AmbientStatusDot, AmbientStatusDotProps, HeaderStatusInteractiveDriver,
    PipelineView,
};
use leptos::prelude::*;
use shared::models::{
    CatalogStats, CatalogStatusResponse, DbStatus, HealthResponse, HealthStatus, WorkerLaneStatus,
};

fn sample_catalog() -> CatalogStatusResponse {
    CatalogStatusResponse {
        total_shows: 100,
        last_synced_at: Some("2026-10-18T20:00:00Z".into()),
        sync_metadata: None,
        stats: CatalogStats {
            total_shows: 100,
            detailed_shows: 85,
            last_synced_at: Some("2026-10-18T20:00:00Z".into()),
            cached_images: 40,
            total_images: 50,
            shows_with_episodes: 90,
            pending_updates: 0,
        },
        is_syncing: true,
        pending_updates: 0,
        worker_lanes: vec![
            WorkerLaneStatus {
                name: "Catalog Data".into(),
                state: "working".into(),
                processed_count: 85,
                error_count: 0,
                is_throttled: false,
            },
            WorkerLaneStatus {
                name: "Poster Cache".into(),
                state: "idle".into(),
                processed_count: 40,
                error_count: 0,
                is_throttled: false,
            },
        ],
    }
}

fn sample_health() -> HealthResponse {
    HealthResponse {
        status: HealthStatus::Ok,
        database: DbStatus::Connected,
        version: "0.1.0".into(),
        uptime_seconds: 120,
    }
}

#[tokio::test]
async fn bdd_given_header_when_mounted_then_exactly_one_ambient_dot_visible_with_zero_permanent_text(
) {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = HeaderStatusInteractiveDriver::new(true);
            driver.dispatch_poll(Some(&sample_health()), Some(&sample_catalog()));

            let html = driver.render();

            // GIVEN the application header WHEN mounted in the UI
            // THEN exactly one ambient status dot SHALL be visible
            assert_eq!(
                html.matches("ambient-status-dot").count(),
                1,
                "Exactly one ambient status dot must be rendered"
            );
            assert!(
                html.contains("dot-syncing") || html.contains("dot-connected"),
                "Ambient dot must reflect engine status class"
            );

            // AND no permanent text counts SHALL appear on the header bar
            assert!(
                !html.contains("status-counts"),
                "Header status pill must NOT contain permanent status-counts element"
            );
            assert!(
                !html.contains("85 meta •"),
                "Header status pill must NOT render permanent ratio or count strings"
            );
            assert!(
                !html.contains("telemetry-card"),
                "Hover card popover must remain closed when not hovered"
            );
        })
        .await;
}

#[tokio::test]
async fn bdd_given_hover_on_ambient_dot_when_hovered_then_displays_dual_pipeline_metrics() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = HeaderStatusInteractiveDriver::new(true);
            driver.dispatch_poll(Some(&sample_health()), Some(&sample_catalog()));

            // GIVEN mouse hover on ambient dot
            driver.hover();
            let html = driver.render();

            // THEN a popover card displays dual pipeline metrics (Catalog Data & Poster Cache)
            assert!(
                html.contains("telemetry-card"),
                "Popover card must be visible on hover"
            );
            assert!(
                html.contains("Catalog Data"),
                "Card must display 'Catalog Data' pipeline"
            );
            assert!(
                html.contains("Poster Cache"),
                "Card must display 'Poster Cache' pipeline"
            );

            // Telemetry values for Catalog Data: 85% / 15 pending
            assert!(html.contains("85.0%"));
            assert!(html.contains("15 pending"));

            // Telemetry values for Poster Cache: 40/50 = 80.0% / 10 pending
            assert!(html.contains("80.0%"));
            assert!(html.contains("10 pending"));

            // Last sync timestamp
            assert!(html.contains("Last sync"));

            // WHEN hover ends, card hides
            driver.unhover();
            let unhovered_html = driver.render();
            assert!(
                !unhovered_html.contains("telemetry-card"),
                "Popover card must hide when unhovered"
            );
        })
        .await;
}

#[test]
fn compute_pipeline_views_produces_dual_pipelines() {
    let catalog = sample_catalog();
    let pipelines: [PipelineView; 2] = compute_pipeline_views("dot-connected", Some(&catalog));

    assert_eq!(pipelines.len(), 2);
    assert_eq!(pipelines[0].name, "Catalog Data");
    assert_eq!(pipelines[1].name, "Poster Cache");

    assert_eq!(pipelines[0].percent, 85.0);
    assert_eq!(pipelines[0].pending, 15);
    assert_eq!(pipelines[0].state, "working");

    assert_eq!(pipelines[1].percent, 80.0);
    assert_eq!(pipelines[1].pending, 10);
    assert_eq!(pipelines[1].state, "idle");
}

#[tokio::test]
async fn bdd_ambient_status_dot_keyboard_focus_toggles_card() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let dot_class = Signal::derive(|| "dot-connected".to_string());
            let catalog = sample_catalog();
            let pipelines =
                Signal::derive(move || compute_pipeline_views("dot-connected", Some(&catalog)));
            let last_synced = Signal::derive(|| Some("2026-10-18T20:00:00Z".to_string()));
            let card_open = RwSignal::new(false);

            let render = move || {
                AmbientStatusDot(AmbientStatusDotProps {
                    dot_class,
                    pipelines,
                    last_synced_at: last_synced,
                    card_open,
                })
                .into_view()
                .to_html()
            };

            let initial_html = render();
            assert!(initial_html.contains("ambient-status-dot"));
            assert!(initial_html.contains("dot-connected"));
            assert!(!initial_html.contains("telemetry-card"));

            // Focus in
            card_open.set(true);
            let focused_html = render();
            assert!(focused_html.contains("telemetry-card"));
            assert!(focused_html.contains("Catalog Data"));
            assert!(focused_html.contains("Poster Cache"));

            // Focus out
            card_open.set(false);
            let blurred_html = render();
            assert!(!blurred_html.contains("telemetry-card"));
        })
        .await;
}

#[test]
fn compute_pipeline_views_handles_offline_and_loading_states() {
    let offline_views = compute_pipeline_views("dot-error", None);
    assert_eq!(offline_views[0].dot_class, "dot-error");
    assert_eq!(offline_views[0].state, "offline");
    assert_eq!(offline_views[0].percent, 0.0);
    assert_eq!(offline_views[0].pending, 0);

    assert_eq!(offline_views[1].dot_class, "dot-error");
    assert_eq!(offline_views[1].state, "offline");
    assert_eq!(offline_views[1].percent, 0.0);
    assert_eq!(offline_views[1].pending, 0);

    let loading_views = compute_pipeline_views("dot-loading", None);
    assert_eq!(loading_views[0].dot_class, "dot-loading");
    assert_eq!(loading_views[0].state, "offline");
    assert_eq!(loading_views[1].dot_class, "dot-loading");
    assert_eq!(loading_views[1].state, "offline");
}

#[test]
fn compute_pipeline_views_handles_syncing_without_workers_and_zero_totals() {
    let mut catalog = CatalogStatusResponse {
        is_syncing: true,
        stats: shared::CatalogStats {
            total_shows: 50,
            detailed_shows: 25,
            shows_with_episodes: 25,
            total_images: 0, // Triggers fallback to total_shows
            cached_images: 10,
            ..Default::default()
        },
        ..Default::default()
    };

    let views = compute_pipeline_views("dot-connected", Some(&catalog));
    assert_eq!(views[0].name, "Catalog Data");
    assert_eq!(views[0].dot_class, "dot-syncing");
    assert_eq!(views[0].state, "working");
    assert_eq!(views[0].percent, 50.0);
    assert_eq!(views[0].pending, 25);

    assert_eq!(views[1].name, "Poster Cache");
    assert_eq!(views[1].dot_class, "dot-syncing");
    assert_eq!(views[1].state, "working");
    assert_eq!(views[1].percent, 20.0);
    assert_eq!(views[1].pending, 40);

    // Idle without workers
    catalog.is_syncing = false;
    let idle_views = compute_pipeline_views("dot-connected", Some(&catalog));
    assert_eq!(idle_views[0].state, "idle");
    assert_eq!(idle_views[0].dot_class, "dot-connected");
    assert_eq!(idle_views[1].state, "idle");
    assert_eq!(idle_views[1].dot_class, "dot-connected");
}

#[test]
fn compute_pipeline_views_catalog_data_requires_both_metadata_and_episodes() {
    let mut catalog = CatalogStatusResponse::default();
    catalog.stats.total_shows = 100;
    catalog.stats.detailed_shows = 100; // 100% metadata
    catalog.stats.shows_with_episodes = 40; // only 40% episodes
    catalog.stats.total_images = 100;
    catalog.stats.cached_images = 100;

    let views = compute_pipeline_views("dot-connected", Some(&catalog));
    assert_eq!(views[0].name, "Catalog Data");
    // Catalog Data progress should not prematurely report 100% while episodes are pending
    assert_eq!(views[0].percent, 40.0);
    assert_eq!(views[0].pending, 60);
}

#[test]
fn compute_pipeline_views_handles_degraded_and_syncing_workers() {
    let catalog = CatalogStatusResponse {
        total_shows: 100,
        last_synced_at: None,
        sync_metadata: None,
        stats: CatalogStats {
            total_shows: 100,
            detailed_shows: 50,
            last_synced_at: None,
            cached_images: 20,
            total_images: 50,
            shows_with_episodes: 0,
            pending_updates: 0,
        },
        is_syncing: false,
        pending_updates: 0,
        worker_lanes: vec![
            WorkerLaneStatus {
                name: "Catalog Data".into(),
                state: "prefetching".into(),
                processed_count: 50,
                error_count: 2,
                is_throttled: false,
            },
            WorkerLaneStatus {
                name: "Poster Cache".into(),
                state: "downloading".into(),
                processed_count: 20,
                error_count: 0,
                is_throttled: true,
            },
        ],
    };

    let views = compute_pipeline_views("dot-connected", Some(&catalog));
    assert_eq!(views[0].dot_class, "dot-degraded");
    assert_eq!(views[0].state, "prefetching");
    assert_eq!(views[1].dot_class, "dot-degraded");
    assert_eq!(views[1].state, "downloading");

    // Worker with state != idle but error_count == 0 and not throttled
    let active_catalog = CatalogStatusResponse {
        worker_lanes: vec![
            WorkerLaneStatus {
                name: "Catalog Data".into(),
                state: "prefetching".into(),
                processed_count: 50,
                error_count: 0,
                is_throttled: false,
            },
            WorkerLaneStatus {
                name: "Poster Cache".into(),
                state: "downloading".into(),
                processed_count: 20,
                error_count: 0,
                is_throttled: false,
            },
        ],
        ..catalog
    };
    let active_views = compute_pipeline_views("dot-connected", Some(&active_catalog));
    assert_eq!(active_views[0].dot_class, "dot-syncing");
    assert_eq!(active_views[1].dot_class, "dot-syncing");
}

#[tokio::test]
async fn bdd_given_header_when_rendered_then_status_pill_inner_does_not_render_native_title() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = HeaderStatusInteractiveDriver::new(true);
            driver.dispatch_poll(Some(&sample_health()), Some(&sample_catalog()));

            let html = driver.render();

            // GIVEN the application header WHEN rendered
            // THEN .status-pill-inner SHALL NOT include a native title attribute to prevent duplicate browser popups
            assert!(
                html.contains("status-pill-inner"),
                "Must render .status-pill-inner container"
            );
            assert!(
                !html.contains("title="),
                "Expected no native summary title attribute on .status-pill-inner, got: {}",
                html
            );
        })
        .await;
}

#[test]
fn test_telemetry_card_css_anchoring_and_hover_gap_bridge() {
    let css = include_str!("../style/main.css");

    // .telemetry-card popover in main.css SHALL be styled with relative right-aligned anchoring
    // at right: 0; left: auto; top: calc(100% + 0.5rem)
    assert!(
        css.contains("top: calc(100% + 0.5rem);"),
        "CSS must position .telemetry-card with top: calc(100% + 0.5rem)"
    );
    assert!(
        css.contains("right: 0;"),
        "CSS must position .telemetry-card with right: 0"
    );
    assert!(
        css.contains("left: auto;"),
        "CSS must position .telemetry-card with left: auto"
    );

    // .telemetry-card::before pseudo-element bridge for hover gap elimination
    assert!(
        css.contains(".telemetry-card::before"),
        "CSS must define .telemetry-card::before bridge to eliminate hover gap"
    );

    // .status-pill-inner must have position: relative for correct anchoring
    assert!(
        css.contains(".status-pill-inner {\n  position: relative;"),
        ".status-pill-inner must have position: relative for anchoring"
    );
}

#[tokio::test]
async fn bdd_given_status_pill_when_mouse_enters_then_telemetry_card_opens_and_stays_open_on_card_hover(
) {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = HeaderStatusInteractiveDriver::new(true);
            driver.dispatch_poll(Some(&sample_health()), Some(&sample_catalog()));

            // Initially card is closed
            assert!(!driver.card_open.get_untracked());
            assert!(!driver.render().contains("telemetry-card"));

            // GIVEN the status pill WHEN mouse enters .status-pill-inner
            driver.hover();
            assert!(driver.card_open.get_untracked());
            let open_html = driver.render();
            assert!(open_html.contains("telemetry-card"));

            // GIVEN cursor moves into the telemetry card THEN it remains open without dismissing
            // (card_open remains true while inside telemetry-card)
            frontend::components::header::ambient_dot::set_card_open(driver.card_open, true);
            assert!(driver.card_open.get_untracked());
            assert!(driver.render().contains("telemetry-card"));

            // WHEN unhovered completely
            driver.unhover();
            assert!(!driver.card_open.get_untracked());
            assert!(!driver.render().contains("telemetry-card"));
        })
        .await;
}

#[test]
fn bdd_given_catalog_when_computing_status_tooltip_then_formats_metadata_and_image_counts() {
    let catalog = sample_catalog();
    let healthy = sample_health();

    let tooltip = frontend::components::header::status::compute_status_tooltip(
        Some(&healthy),
        Some(&catalog),
        None,
    );
    assert_eq!(
        tooltip,
        "100 shows indexed • Syncing • SQLite WAL Connected"
    );

    let mut idle_catalog = sample_catalog();
    idle_catalog.is_syncing = false;
    idle_catalog.pending_updates = 0;
    let idle_tooltip = frontend::components::header::status::compute_status_tooltip(
        Some(&healthy),
        Some(&idle_catalog),
        None,
    );
    assert_eq!(
        idle_tooltip,
        "100 shows indexed • Up to date • SQLite WAL Connected"
    );

    // Degraded / dropped poll with latch connected
    let latch = frontend::components::header::status::StatusHysteresisLatch::with_initial(3, true);
    let cached_tooltip =
        frontend::components::header::status::compute_status_tooltip(None, None, Some(&latch));
    assert_eq!(cached_tooltip, "SQLite WAL Connected • Catalog ready");

    // Offline / failed latch
    let mut dead_latch =
        frontend::components::header::status::StatusHysteresisLatch::with_initial(3, false);
    dead_latch.record_poll(false);
    let offline_tooltip =
        frontend::components::header::status::compute_status_tooltip(None, None, Some(&dead_latch));
    assert_eq!(offline_tooltip, "Failed to connect to local engine");
}

#[tokio::test]
async fn test_header_status_interactive_driver_offline_initialization() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = HeaderStatusInteractiveDriver::new(false);
            assert_eq!(driver.dot_class.get_untracked(), "dot-loading");
            assert!(!driver.card_open.get_untracked());
        })
        .await;
}

#[test]
fn test_compute_lane_views_dot_loading_fallback() {
    let views = frontend::components::header::ambient_dot::compute_lane_views("dot-loading", None);
    assert_eq!(views[0].dot_class, "dot-loading");

    let views_err =
        frontend::components::header::ambient_dot::compute_lane_views("dot-error", None);
    assert_eq!(views_err[0].dot_class, "dot-error");
    assert_eq!(views_err[0].state, "offline");

    let mut catalog = sample_catalog();
    let views_conn = frontend::components::header::ambient_dot::compute_lane_views(
        "dot-connected",
        Some(&catalog),
    );
    assert_eq!(views_conn[0].dot_class, "dot-syncing");

    catalog.is_syncing = false;
    let views_idle = frontend::components::header::ambient_dot::compute_lane_views(
        "dot-connected",
        Some(&catalog),
    );
    assert_eq!(views_idle[0].dot_class, "dot-connected");
}

#[test]
fn test_compute_status_dot_class_direct() {
    assert_eq!(
        frontend::components::header::status::compute_status_dot_class(None, None, true),
        "dot-loading"
    );
    assert_eq!(
        frontend::components::header::status::compute_status_dot_class(None, None, false),
        "dot-error"
    );
}

#[test]
fn test_format_updating_badge_reexport() {
    assert_eq!(
        frontend::components::header::status::format_updating_badge(5),
        "Updating (5 shows)..."
    );
}

#[test]
fn test_compute_pipeline_views_all_branches() {
    let catalog = sample_catalog();

    let views_err = frontend::components::header::ambient_dot::compute_pipeline_views(
        "dot-error",
        Some(&catalog),
    );
    assert_eq!(views_err[0].dot_class, "dot-error");
    assert_eq!(views_err[0].state, "offline");
    assert_eq!(views_err[1].dot_class, "dot-error");
    assert_eq!(views_err[1].state, "offline");

    let views_loading = frontend::components::header::ambient_dot::compute_pipeline_views(
        "dot-loading",
        Some(&catalog),
    );
    assert_eq!(views_loading[0].dot_class, "dot-loading");
    assert_eq!(views_loading[0].state, "offline");

    let views_none =
        frontend::components::header::ambient_dot::compute_pipeline_views("dot-connected", None);
    assert_eq!(views_none[0].state, "idle");
    assert_eq!(views_none[1].state, "idle");
}

#[test]
fn test_status_hysteresis_latch_full_coverage() {
    let latch_def = frontend::components::header::status::StatusHysteresisLatch::default();
    assert_eq!(latch_def.failure_threshold(), 3);
    assert_eq!(latch_def.consecutive_failures(), 0);
    assert!(!latch_def.is_connected());

    let mut latch_custom = frontend::components::header::status::StatusHysteresisLatch::new(5);
    assert_eq!(latch_custom.failure_threshold(), 5);
    assert_eq!(latch_custom.consecutive_failures(), 0);
    assert!(!latch_custom.is_connected());

    latch_custom.reset_success();
    assert!(latch_custom.is_connected());
    assert_eq!(latch_custom.consecutive_failures(), 0);
}

#[test]
fn test_compute_status_dot_class_with_latch_all_branches() {
    let healthy = sample_health();
    assert_eq!(
        frontend::components::header::status::compute_status_dot_class_with_latch(
            Some(&healthy),
            None,
            false,
            None
        ),
        "dot-connected"
    );

    let degraded_health = HealthResponse {
        status: HealthStatus::Degraded,
        database: DbStatus::Connected,
        version: "0.1.0".into(),
        uptime_seconds: 100,
    };
    assert_eq!(
        frontend::components::header::status::compute_status_dot_class_with_latch(
            Some(&degraded_health),
            None,
            false,
            None
        ),
        "dot-degraded"
    );

    let disconnected_db = HealthResponse {
        status: HealthStatus::Ok,
        database: DbStatus::Disconnected,
        version: "0.1.0".into(),
        uptime_seconds: 100,
    };
    assert_eq!(
        frontend::components::header::status::compute_status_dot_class_with_latch(
            Some(&disconnected_db),
            None,
            false,
            None
        ),
        "dot-degraded"
    );

    let down_health = HealthResponse {
        status: HealthStatus::Down,
        database: DbStatus::Connected,
        version: "0.1.0".into(),
        uptime_seconds: 100,
    };
    assert_eq!(
        frontend::components::header::status::compute_status_dot_class_with_latch(
            Some(&down_health),
            None,
            false,
            None
        ),
        "dot-error"
    );

    let latch_connected =
        frontend::components::header::status::StatusHysteresisLatch::with_initial(3, true);
    assert_eq!(
        frontend::components::header::status::compute_status_dot_class_with_latch(
            None,
            None,
            false,
            Some(&latch_connected)
        ),
        "dot-connected"
    );

    let latch_disconnected =
        frontend::components::header::status::StatusHysteresisLatch::with_initial(3, false);
    assert_eq!(
        frontend::components::header::status::compute_status_dot_class_with_latch(
            None,
            None,
            false,
            Some(&latch_disconnected)
        ),
        "dot-error"
    );

    assert_eq!(
        frontend::components::header::status::compute_status_dot_class_with_latch(
            None, None, false, None
        ),
        "dot-error"
    );
}

#[test]
fn test_compute_status_tooltip_handles_all_permutations() {
    let healthy = sample_health();

    // Total == 0 branch with sync false
    let mut zero_cat = CatalogStatusResponse::default();
    zero_cat.total_shows = 0;
    zero_cat.stats.total_shows = 0;
    zero_cat.is_syncing = false;
    zero_cat.pending_updates = 0;
    let tooltip_zero = frontend::components::header::status::compute_status_tooltip(
        Some(&healthy),
        Some(&zero_cat),
        None,
    );
    assert_eq!(
        tooltip_zero,
        "0 shows indexed • Up to date • SQLite WAL Connected"
    );

    // Catalog is None, health is Some
    let tooltip_health_only =
        frontend::components::header::status::compute_status_tooltip(Some(&healthy), None, None);
    assert_eq!(tooltip_health_only, "SQLite WAL Connected • Catalog ready");

    // Catalog is None, health is None, latch is None
    let tooltip_none =
        frontend::components::header::status::compute_status_tooltip(None, None, None);
    assert_eq!(tooltip_none, "Failed to connect to local engine");
}

#[tokio::test]
async fn test_update_header_status_from_poll_exercises_all_branches() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let catalog_signal = RwSignal::new(None);
            let latch = RwSignal::new(
                frontend::components::header::status::StatusHysteresisLatch::with_initial(3, true),
            );
            let dot_class = RwSignal::new("dot-loading".to_string());
            let ratio_text = RwSignal::new("Connecting...".to_string());
            let tooltip_text = RwSignal::new("Connecting...".to_string());
            let pending_updates = RwSignal::new(0);

            let healthy = sample_health();

            // Branch 1: catalog with pending_updates > 0 and total > 0
            let cat1 = CatalogStatusResponse {
                pending_updates: 12,
                stats: shared::CatalogStats {
                    total_shows: 100,
                    detailed_shows: 50,
                    cached_images: 25,
                    ..Default::default()
                },
                ..Default::default()
            };
            frontend::components::header::status::update_header_status_from_poll(
                Some(&healthy),
                Some(&cat1),
                catalog_signal,
                latch,
                dot_class,
                ratio_text,
                tooltip_text,
                pending_updates,
            );
            assert_eq!(pending_updates.get(), 12);
            assert_eq!(ratio_text.get(), "50 meta • 25 img / 100");

            // Branch 2: catalog with pending_updates == 0, using stats.pending_updates
            let cat2 = CatalogStatusResponse {
                pending_updates: 0,
                stats: shared::CatalogStats {
                    pending_updates: 7,
                    total_shows: 100,
                    ..Default::default()
                },
                ..Default::default()
            };
            frontend::components::header::status::update_header_status_from_poll(
                Some(&healthy),
                Some(&cat2),
                catalog_signal,
                latch,
                dot_class,
                ratio_text,
                tooltip_text,
                pending_updates,
            );
            assert_eq!(pending_updates.get(), 7);

            // Branch 3: catalog with total == 0 and health.is_some() -> "Ready"
            let mut cat3 = CatalogStatusResponse::default();
            cat3.stats.total_shows = 0;
            frontend::components::header::status::update_header_status_from_poll(
                Some(&healthy),
                Some(&cat3),
                catalog_signal,
                latch,
                dot_class,
                ratio_text,
                tooltip_text,
                pending_updates,
            );
            assert_eq!(ratio_text.get(), "Ready");

            // Branch 4: catalog with total == 0 and health.is_none() -> "Connecting..."
            frontend::components::header::status::update_header_status_from_poll(
                None,
                Some(&cat3),
                catalog_signal,
                latch,
                dot_class,
                ratio_text,
                tooltip_text,
                pending_updates,
            );
            assert_eq!(ratio_text.get(), "Connecting...");

            // Branch 5: catalog is None and health.is_some() -> "Ready" and catalog ready tooltip
            frontend::components::header::status::update_header_status_from_poll(
                Some(&healthy),
                None,
                catalog_signal,
                latch,
                dot_class,
                ratio_text,
                tooltip_text,
                pending_updates,
            );
            assert_eq!(ratio_text.get(), "Ready");
            assert_eq!(tooltip_text.get(), "SQLite WAL Connected • Catalog ready");

            // Branch 6: transient dropped poll with latch still connected
            ratio_text.set("Sticky Ratio".to_string());
            frontend::components::header::status::update_header_status_from_poll(
                None,
                None,
                catalog_signal,
                latch,
                dot_class,
                ratio_text,
                tooltip_text,
                pending_updates,
            );
            // Hysteresis latch failure count is now 1 (out of 3), so latch is still connected
            assert_eq!(ratio_text.get(), "Sticky Ratio");

            // Branch 7: dropped polls until latch is disconnected -> dot-error, Offline
            frontend::components::header::status::update_header_status_from_poll(
                None,
                None,
                catalog_signal,
                latch,
                dot_class,
                ratio_text,
                tooltip_text,
                pending_updates,
            ); // failure 2
            frontend::components::header::status::update_header_status_from_poll(
                None,
                None,
                catalog_signal,
                latch,
                dot_class,
                ratio_text,
                tooltip_text,
                pending_updates,
            ); // failure 3 -> disconnects latch!
            assert_eq!(dot_class.get(), "dot-error");
            assert_eq!(ratio_text.get(), "Offline");
            assert_eq!(tooltip_text.get(), "Failed to connect to local engine");
        })
        .await;
}
