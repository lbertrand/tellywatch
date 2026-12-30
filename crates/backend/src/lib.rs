pub mod app;
pub mod assets;
pub mod launcher;
pub mod routes;
pub mod state;
pub mod worker;

use axum::{routing::get, Router};

pub use app::TellywatchApp;
pub use assets::{static_asset_handler, EmbeddedAssets};
pub use launcher::{
    format_help_text, resolve_cli_action, resolve_launcher_mode, resolve_parent_pid,
    resolve_port_arg, spawn_parent_death_watcher, spawn_parent_death_watcher_with_checker,
    BrowserLauncher, CliAction, LauncherError, LauncherMode, NoopBrowserLauncher,
    OsProcessLivenessChecker, ProcessLivenessChecker, SystemBrowserLauncher,
};
pub use routes::{
    add_ignored_show_handler, add_to_watchlist_handler, catalog_status_handler,
    get_backup_status_handler, get_catalog_status_handler, get_config_handler,
    get_dashboard_handler, get_epg_config_handler, get_ignored_shows_handler, get_schedule_handler,
    get_show_detail, get_show_progress_handler, get_show_seasons_handler,
    get_streaming_availability_config_handler, get_subscriptions_handler, get_watchlist_handler,
    google_auth_url_handler, google_disconnect_handler, google_oauth_callback_handler,
    health_handler, remove_from_watchlist_handler, remove_ignored_show_by_key_handler,
    remove_ignored_show_handler, reset_watch_handler, restore_db_snapshot_handler,
    restore_user_data_handler, search_handler, search_shows_handler, set_config_handler,
    set_epg_config_handler, set_streaming_availability_config_handler, sync_catalog_handler,
    sync_db_snapshot_handler, sync_epg_handler, sync_schedule_handler, sync_streaming_availability,
    sync_streaming_availability_handler, sync_uk_epg, sync_uk_schedule, sync_user_data_handler,
    system_status_handler, toggle_episode_watch_handler, toggle_season_watch_handler,
    toggle_series_watch_handler, update_backup_config_handler, update_subscriptions_handler,
    BackupState, CatalogState, CatalogStatusResponse, ConfigState, DashboardRouter, DashboardState,
    EpisodeWatchPayload, IgnoredShowState, ResetWatchPayload, ScheduleState, SeasonWatchPayload,
    SeriesWatchPayload, ShowsRouter, ShowsState, SubscriptionState, SyncResponse, WatchlistState,
};
pub use state::ServerState;
pub use worker::{
    run_daily_sync_loop, run_daily_sync_loop_with_initial_delay, run_recurring_seeder_loop,
    spawn_daily_sync_runner, spawn_daily_sync_runner_with_initial_delay,
    spawn_provider_sync_worker, spawn_recurring_tmdb_seeder_worker, spawn_tmdb_seeder_worker,
    spawn_trending_refresh_worker, spawn_worker_coordinator, sync_tmdb_providers,
    CloudBackupCoordinator, CycleOutcome, DailySyncCoordinator, DailySyncService,
    ManualSyncCommand, WorkerCoordinator,
};

/// Constructs the Axum application router with health endpoint, config endpoints, schedule endpoint, catalog endpoints, image endpoint, watchlist endpoints, and static asset fallback.
pub fn create_router(state: ServerState) -> Router {
    Router::new()
        .route("/api/v1/health", get(health_handler))
        .route("/api/v1/status", get(system_status_handler))
        .route("/api/v1/dashboard", get(get_dashboard_handler))
        .route(
            "/api/v1/config",
            get(get_config_handler).post(set_config_handler),
        )
        .route(
            "/api/v1/config/tmdb",
            axum::routing::post(set_config_handler),
        )
        .route(
            "/api/v1/config/epg",
            get(get_epg_config_handler).post(set_epg_config_handler),
        )
        .route(
            "/api/v1/config/streaming-availability",
            get(get_streaming_availability_config_handler)
                .post(set_streaming_availability_config_handler),
        )
        .route(
            "/api/v1/config/subscriptions",
            get(get_subscriptions_handler).post(update_subscriptions_handler),
        )
        .route("/api/v1/schedule", get(get_schedule_handler))
        .route(
            "/api/v1/schedule/sync",
            axum::routing::post(sync_schedule_handler),
        )
        .route(
            "/api/v1/schedule/epg/sync",
            axum::routing::post(sync_epg_handler),
        )
        .route(
            "/api/v1/schedule/streaming-availability/sync",
            axum::routing::post(sync_streaming_availability_handler),
        )
        .route("/api/v1/shows/search", get(search_shows_handler))
        .route("/api/v1/shows/{id}", get(get_show_detail))
        .route("/api/v1/catalog/status", get(get_catalog_status_handler))
        .route(
            "/api/v1/catalog/sync",
            axum::routing::post(sync_catalog_handler),
        )
        .route("/api/v1/watchlist", get(get_watchlist_handler))
        .route(
            "/api/v1/watchlist/{id}",
            axum::routing::post(add_to_watchlist_handler).delete(remove_from_watchlist_handler),
        )
        .route(
            "/api/v1/ignored",
            get(get_ignored_shows_handler).post(add_ignored_show_handler),
        )
        .route(
            "/api/v1/ignored/remove",
            axum::routing::post(remove_ignored_show_by_key_handler),
        )
        .route(
            "/api/v1/ignored/{id}",
            axum::routing::delete(remove_ignored_show_handler),
        )
        .route(
            "/api/v1/shows/{id}/progress",
            get(get_show_progress_handler),
        )
        .route("/api/v1/shows/{id}/seasons", get(get_show_seasons_handler))
        .route(
            "/api/v1/watch/episode",
            axum::routing::post(toggle_episode_watch_handler),
        )
        .route(
            "/api/v1/watch/season",
            axum::routing::post(toggle_season_watch_handler),
        )
        .route(
            "/api/v1/watch/series",
            axum::routing::post(toggle_series_watch_handler),
        )
        .route(
            "/api/v1/watch/reset",
            axum::routing::post(reset_watch_handler),
        )
        .route("/api/v1/backup/status", get(get_backup_status_handler))
        .route(
            "/api/v1/backup/config",
            axum::routing::post(update_backup_config_handler),
        )
        .route(
            "/api/v1/backup/google/auth-url",
            get(google_auth_url_handler),
        )
        .route(
            "/api/v1/backup/google/callback",
            get(google_oauth_callback_handler),
        )
        .route(
            "/api/v1/backup/google/disconnect",
            axum::routing::post(google_disconnect_handler),
        )
        .route(
            "/api/v1/backup/sync",
            axum::routing::post(sync_user_data_handler),
        )
        .route(
            "/api/v1/backup/restore",
            axum::routing::post(restore_user_data_handler),
        )
        .route(
            "/api/v1/backup/db/sync",
            axum::routing::post(sync_db_snapshot_handler),
        )
        .route(
            "/api/v1/backup/db/restore",
            axum::routing::post(restore_db_snapshot_handler),
        )
        .fallback(static_asset_handler)
        .layer(tower_http::compression::CompressionLayer::new())
        .with_state(state)
}

/// Prepares the Axum router and triggers browser launch for a target address.
pub fn prepare_server<L: BrowserLauncher>(
    state: ServerState,
    addr: std::net::SocketAddr,
    launcher: &L,
) -> (String, Router) {
    let url = format!("http://{addr}");
    if let Err(error) = launcher.open_url(&url) {
        tracing::warn!("Failed to open system browser: {error}");
    }
    let app = TellywatchApp::new(state);
    (url, app.into_router())
}

/// Listens for termination signals (Ctrl+C / SIGINT, and SIGTERM on Unix).
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!("Failed to install Ctrl+C signal handler: {error}");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!("Failed to install SIGTERM signal handler: {error}");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {
            tracing::info!("Received SIGINT (Ctrl+C), initiating graceful shutdown...");
        },
        _ = terminate => {
            tracing::info!("Received SIGTERM, initiating graceful shutdown...");
        },
    }
}

/// Runs the Axum HTTP server with graceful shutdown driven by a custom shutdown future.
pub async fn run_server_with_shutdown<L: BrowserLauncher, F>(
    state: ServerState,
    listener: tokio::net::TcpListener,
    launcher: L,
    signal: F,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let addr = listener.local_addr()?;
    let (_url, app) = prepare_server(state, addr, &launcher);
    axum::serve(listener, app)
        .with_graceful_shutdown(signal)
        .await?;
    tracing::info!("Axum server shutdown complete");
    Ok(())
}

/// Runs the Axum HTTP server with a dependency-injected `BrowserLauncher`.
///
/// WHEN server starts successfully, it SHALL invoke `BrowserLauncher::open_url(...)`
/// with the bound HTTP address before serving web traffic.
pub async fn run_server_with_launcher<L: BrowserLauncher>(
    state: ServerState,
    listener: tokio::net::TcpListener,
    launcher: L,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_server_with_shutdown(state, listener, launcher, shutdown_signal()).await
}

/// Runs the Axum HTTP server using the default `SystemBrowserLauncher`.
pub async fn run_server(
    state: ServerState,
    listener: tokio::net::TcpListener,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_server_with_launcher(state, listener, SystemBrowserLauncher).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{Request, StatusCode};
    use engine::MockStorageEngine;
    use std::sync::Arc;
    use tower::ServiceExt;

    #[tokio::test]
    async fn router_initialization_and_schedule_route_matching() {
        let mock_engine = Arc::new(MockStorageEngine::new());
        let state = ServerState::with_engine(mock_engine);
        let app = create_router(state);

        let request = Request::builder()
            .uri("/api/v1/schedule")
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
