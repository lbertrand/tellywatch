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
                !html.contains("85 meta"),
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
