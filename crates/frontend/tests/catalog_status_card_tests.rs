#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::settings::catalog_status::{
    execute_catalog_sync, format_catalog_count, format_last_synced, format_sync_outcome_badge,
    CatalogStatusCard, CatalogStatusCardProps, CatalogSyncResult,
};
use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, SyncOutcome, SyncResponse};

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

            let total_shows = RwSignal::new(350);
            let last_synced_at = RwSignal::new(Some("2026-09-18T14:30:00Z".to_string()));
            let sync_outcome = RwSignal::new(Some("failed".to_string()));

            let html = CatalogStatusCard(CatalogStatusCardProps {
                initial_total_shows: Some(350),
                initial_last_synced_at: Some("2026-09-18T14:30:00Z".to_string()),
                initial_outcome: Some("failed".to_string()),
                is_syncing: None,
                total_shows: Some(total_shows),
                last_synced_at: Some(last_synced_at),
                sync_outcome: Some(sync_outcome),
                sync_error: None,
                on_sync_now: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("350 shows"));
            assert!(html.contains("2026-09-18 14:30:00 UTC"));
            assert!(html.contains("catalog-sync-badge status-failed"));
            assert!(html.contains("Failed"));
            assert!(html.contains("btn-sync-now"));
        })
        .await;
}
