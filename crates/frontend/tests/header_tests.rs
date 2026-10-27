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
    let mut catalog = CatalogStatusResponse::default();
    catalog.is_syncing = true;
    catalog.stats.total_shows = 50;
    catalog.stats.detailed_shows = 25;
    catalog.stats.total_images = 0; // Triggers fallback to total_shows
    catalog.stats.cached_images = 10;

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
async fn bdd_given_header_when_rendered_then_status_pill_inner_renders_summary_title() {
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
            // THEN .status-pill-inner SHALL include a title attribute containing metadata and cached image counts
            assert!(
                html.contains("status-pill-inner"),
                "Must render .status-pill-inner container"
            );
            assert!(
                html.contains(
                    "title=\"85 metadata (85.0%) • 40 images cached (40.0%) of 100 indexed"
                ),
                "Expected summary title attribute on .status-pill-inner, got: {}",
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
            frontend::components::header::tri_dot::set_card_open(driver.card_open, true);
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
        "85 metadata (85.0%) • 40 images cached (40.0%) of 100 indexed • Prefetcher active • SQLite WAL Connected"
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
