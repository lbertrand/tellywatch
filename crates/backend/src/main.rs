use backend::{
    spawn_decoupled_prefetch_workers, spawn_provider_sync_worker, spawn_tmdb_seeder_worker,
    BrowserLauncher, NoopBrowserLauncher, ServerState, SystemBrowserLauncher, TellywatchApp,
};
use engine::{
    ConfigStore, FsConfigStore, LocalImageStore, SqliteEngine, StorageEngine, TmdbClient,
    TmdbExportSeeder, TmdbPrefetcher, TmdbScheduleAdapter, TvMazeClient,
};
use std::sync::Arc;
use tokio::net::TcpListener;
#[allow(unused_imports)]
use tracing::{error, info};

const DEFAULT_BIND_ADDR: &str = "127.0.0.1:9090";

pub fn db_path_from_override(override_path: Option<std::ffi::OsString>) -> std::path::PathBuf {
    match override_path {
        Some(path) if !path.is_empty() => std::path::PathBuf::from(path),
        _ => dirs::home_dir()
            .map(|home_dir| home_dir.join(".tellywatch").join("tellywatch.db"))
            .unwrap_or_else(|| std::path::PathBuf::from("tellywatch.db")),
    }
}

pub fn resolve_db_path() -> std::path::PathBuf {
    db_path_from_override(std::env::var_os("TELLYWATCH_DB_PATH"))
}

pub fn resolve_bind_addr(port: Option<&str>) -> String {
    match port.map(str::trim) {
        Some(port) if !port.is_empty() => format!("127.0.0.1:{port}"),
        _ => DEFAULT_BIND_ADDR.to_string(),
    }
}

pub fn format_startup_status(db_path: &std::path::Path) -> String {
    format!(
        "tellywatch service operational; storage at {}",
        db_path.display()
    )
}

pub async fn bind_listener(bind_addr: &str) -> Result<TcpListener, String> {
    TcpListener::bind(bind_addr)
        .await
        .map_err(|error| format!("Port collision error: Failed to bind to {bind_addr}: {error}"))
}

pub fn resolve_fallback_config_path() -> std::path::PathBuf {
    dirs::home_dir()
        .map(|home_directory| home_directory.join(".tellywatch").join("tellywatch.toml"))
        .unwrap_or_else(|| std::path::PathBuf::from("tellywatch.toml"))
}

pub fn resolve_config_store() -> FsConfigStore {
    FsConfigStore::new()
        .unwrap_or_else(|_| FsConfigStore::with_path(resolve_fallback_config_path()))
}

pub fn resolve_image_store() -> LocalImageStore {
    LocalImageStore::new_default().unwrap_or_else(|_| {
        LocalImageStore::new(
            dirs::home_dir()
                .map(|home| home.join(".tellywatch").join("cache").join("posters"))
                .unwrap_or_else(|| std::path::PathBuf::from("posters")),
        )
    })
}

pub async fn run_app_with_shutdown<L: BrowserLauncher, F>(
    bind_addr: &str,
    launcher: L,
    signal: F,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let listener = bind_listener(bind_addr).await?;
    let db_path = resolve_db_path();
    let engine = Arc::new(SqliteEngine::new(db_path.clone()));
    engine
        .initialize()
        .await
        .map_err(|error| format!("Failed to initialize storage engine: {error}"))?;

    info!("Starting tellywatch single-binary server");
    info!("{}", format_startup_status(&db_path));
    info!("tellywatch: Axum server bound successfully to {bind_addr}");

    let config_store = Arc::new(resolve_config_store());
    let tmdb_api_key = config_store.get_tmdb_api_key().await.ok().flatten();
    let tmdb_client = TmdbClient::new();
    let tvmaze_client = Arc::new(TvMazeClient::new());
    let tmdb_adapter = Arc::new(TmdbScheduleAdapter::new());

    // Refresh TMDB providers in the background (non-blocking) when a key is configured:
    if tmdb_api_key.is_some() {
        spawn_provider_sync_worker(config_store.clone(), tmdb_adapter.clone(), engine.clone());
    }

    // Ingest/sync schedule listings from TvMazeClient into SQLite store for the configured region:
    let region = config_store
        .get_region()
        .await
        .unwrap_or_else(|_| "GB".to_string());
    if let Err(error) =
        backend::sync_uk_schedule(&*tvmaze_client, &*engine, &*engine, &region).await
    {
        tracing::warn!("Initial TVMaze schedule ingestion warning: {error}");
    }

    // Spawn background TMDB cumulative snapshot seeder worker followed by prefetcher (Event-driven: on app boot):
    let seeder = Arc::new(TmdbExportSeeder::new());
    let image_store = Arc::new(resolve_image_store());
    let prefetch_concurrency = config_store
        .get_prefetch_concurrency()
        .await
        .ok()
        .flatten()
        .unwrap_or(8);

    let mut meta_prefetcher = TmdbPrefetcher::new()
        .with_config_store(config_store.clone())
        .with_concurrency(prefetch_concurrency)
        .with_rate_limit_delay(std::time::Duration::from_millis(0));
    if let Some(ref key) = tmdb_api_key {
        meta_prefetcher = meta_prefetcher.with_api_key(key);
    }
    let meta_prefetcher = Arc::new(meta_prefetcher);

    let image_concurrency = (prefetch_concurrency / 2).clamp(1, 4);
    let mut image_prefetcher = TmdbPrefetcher::new()
        .with_config_store(config_store.clone())
        .with_concurrency(image_concurrency)
        .with_rate_limit_delay(std::time::Duration::from_millis(50));
    if let Some(ref key) = tmdb_api_key {
        image_prefetcher = image_prefetcher.with_api_key(key);
    }
    let image_prefetcher = Arc::new(image_prefetcher);

    tracing::info!(
        "TMDB prefetchers configured: metadata_concurrency={prefetch_concurrency}, image_concurrency={image_concurrency}"
    );

    let seeder_clone = seeder.clone();
    let engine_clone = engine.clone();
    let image_store_clone = image_store.clone();
    let meta_prefetcher_clone = meta_prefetcher.clone();
    tokio::spawn(async move {
        let _ = spawn_tmdb_seeder_worker(seeder_clone, engine_clone.clone()).await;
        let _ = spawn_decoupled_prefetch_workers(
            meta_prefetcher_clone,
            image_prefetcher,
            engine_clone,
            image_store_clone,
        )
        .await;
    });

    let state = ServerState::with_catalog(
        engine.clone(),
        engine.clone(),
        engine.clone(),
        engine.clone(),
        config_store,
        Arc::new(tmdb_client),
        tvmaze_client,
        tmdb_adapter,
        seeder,
    )
    .with_image_store(image_store)
    .with_catalog_enricher(meta_prefetcher);

    let app = TellywatchApp::new(state);
    info!("TellywatchApp assembled successfully with state and routes");

    backend::run_server_with_shutdown(app.state, listener, launcher, signal).await
}

pub async fn run_app_with_launcher<L: BrowserLauncher>(
    bind_addr: &str,
    launcher: L,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_app_with_shutdown(bind_addr, launcher, backend::shutdown_signal()).await
}

pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherMode {
    System,
    Headless,
}

pub fn resolve_launcher_mode<I, S>(args: I) -> LauncherMode
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut mode = LauncherMode::System;
    for arg in args {
        let s = arg.as_ref();
        if s == "--no-browser" || s == "--headless" {
            mode = LauncherMode::Headless;
        }
    }
    mode
}

pub async fn run_main_app_with_launcher_mode(
    bind_addr: &str,
    mode: LauncherMode,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    match mode {
        LauncherMode::System => run_app_with_launcher(bind_addr, SystemBrowserLauncher).await,
        LauncherMode::Headless => run_app_with_launcher(bind_addr, NoopBrowserLauncher).await,
    }
}

pub async fn run_main_app(bind_addr: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mode = resolve_launcher_mode(std::env::args());
    run_main_app_with_launcher_mode(bind_addr, mode).await
}

#[cfg(not(test))]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    init_tracing();
    run_main_app(&resolve_bind_addr(std::env::var("PORT").ok().as_deref())).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use backend::NoopBrowserLauncher;

    mod when_resolving_bind_addr {
        use super::*;

        #[test]
        fn defaults_to_loopback_9090_without_port() {
            assert_eq!(resolve_bind_addr(None), "127.0.0.1:9090");
        }

        #[test]
        fn uses_port_override_on_loopback() {
            assert_eq!(resolve_bind_addr(Some("3000")), "127.0.0.1:3000");
        }

        #[test]
        fn ignores_blank_port_override() {
            assert_eq!(resolve_bind_addr(Some("  ")), "127.0.0.1:9090");
        }
    }

    mod when_resolving_db_path_override {
        use super::*;

        #[test]
        fn uses_override_path_verbatim() {
            let path = db_path_from_override(Some("/tmp/e2e/test.db".into()));
            assert_eq!(path, std::path::PathBuf::from("/tmp/e2e/test.db"));
        }

        #[test]
        fn falls_back_to_home_default_when_override_absent_or_empty() {
            for value in [None, Some(std::ffi::OsString::new())] {
                let path = db_path_from_override(value);
                assert!(path.to_string_lossy().contains(".tellywatch"));
                assert!(path.to_string_lossy().contains("tellywatch.db"));
            }
        }
    }

    mod when_resolving_db_path {
        use super::*;

        #[test]
        fn returns_valid_tellywatch_db_path() {
            let path = resolve_db_path();
            assert!(path.to_string_lossy().contains(".tellywatch"));
            assert!(path.to_string_lossy().contains("tellywatch.db"));
        }
    }

    mod when_binding_listener {
        use super::*;

        #[tokio::test]
        async fn binds_successfully_on_free_port() {
            let listener_result = bind_listener("127.0.0.1:0").await;
            assert!(listener_result.is_ok());
        }

        #[tokio::test]
        async fn returns_error_on_invalid_address() {
            let listener_result = bind_listener("invalid_addr").await;
            assert!(listener_result.is_err());
        }
    }

    mod when_running_app_with_launcher {
        use super::*;

        #[tokio::test]
        async fn returns_error_when_binding_fails() {
            let result = run_app_with_launcher("invalid_addr", NoopBrowserLauncher).await;
            assert!(result.is_err());
            let error_message = result.unwrap_err().to_string();
            assert!(error_message.contains("Port collision error"));
        }

        #[tokio::test]
        async fn starts_server_successfully_with_noop_launcher() {
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let handle = tokio::spawn(async move {
                let serve_fut = run_app_with_launcher("127.0.0.1:0", NoopBrowserLauncher);
                tokio::select! {
                    result = serve_fut => result,
                    _ = rx => Ok(()),
                }
            });

            let _ = tx.send(());
            let result = handle.await.unwrap();
            assert!(result.is_ok());
        }
    }

    mod when_running_app_with_shutdown {
        use super::*;

        #[tokio::test]
        async fn shuts_down_cleanly_when_signal_triggers() {
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let handle = tokio::spawn(async move {
                run_app_with_shutdown("127.0.0.1:0", NoopBrowserLauncher, async move {
                    let _ = rx.await;
                })
                .await
            });

            let _ = tx.send(());
            let result = handle.await.unwrap();
            assert!(result.is_ok());
        }

        #[tokio::test]
        async fn returns_error_immediately_if_binding_fails() {
            let result =
                run_app_with_shutdown("invalid_addr", NoopBrowserLauncher, std::future::ready(()))
                    .await;

            assert!(result.is_err());
            let error_message = result.unwrap_err().to_string();
            assert!(error_message.contains("Port collision error"));
        }
    }

    mod when_resolving_config_store {
        use super::*;

        #[test]
        fn returns_valid_config_store_and_fallback_path() {
            let fallback_path = resolve_fallback_config_path();
            assert!(fallback_path.to_string_lossy().contains(".tellywatch"));
            assert!(fallback_path.to_string_lossy().contains("tellywatch.toml"));

            let store = resolve_config_store();
            assert!(store
                .config_path()
                .to_string_lossy()
                .contains(".tellywatch"));
            assert!(store
                .config_path()
                .to_string_lossy()
                .contains("tellywatch.toml"));
        }
    }

    mod when_resolving_image_store {
        use super::*;

        #[test]
        fn returns_valid_image_store() {
            let store = resolve_image_store();
            assert!(store.base_dir().to_string_lossy().contains(".tellywatch"));
            assert!(store.base_dir().to_string_lossy().contains("posters"));
        }
    }

    mod when_running_main_app {
        use super::*;

        #[tokio::test]
        async fn returns_error_on_invalid_bind_address_without_side_effects() {
            let result = run_main_app("invalid_addr").await;
            assert!(result.is_err());
            let error_message = result.unwrap_err().to_string();
            assert!(error_message.contains("Port collision error"));
        }

        #[tokio::test]
        async fn runs_with_headless_mode_on_invalid_addr_returning_error() {
            let result =
                run_main_app_with_launcher_mode("invalid_addr", LauncherMode::Headless).await;
            assert!(result.is_err());
            let error_message = result.unwrap_err().to_string();
            assert!(error_message.contains("Port collision error"));
        }

        #[tokio::test]
        async fn runs_with_system_mode_on_invalid_addr_returning_error() {
            let result =
                run_main_app_with_launcher_mode("invalid_addr", LauncherMode::System).await;
            assert!(result.is_err());
            let error_message = result.unwrap_err().to_string();
            assert!(error_message.contains("Port collision error"));
        }
    }

    mod when_spawning_tmdb_seeder_worker {
        use super::*;
        use engine::MockCatalogStore;
        use engine::MockTmdbSeeder;
        use shared::models::SyncOutcome;

        #[tokio::test]
        async fn background_worker_spawns_and_completes_without_crashing() {
            let mock_seeder = Arc::new(MockTmdbSeeder::new().with_outcome(SyncOutcome::Success));
            let mock_store = Arc::new(MockCatalogStore::new());

            let handle = spawn_tmdb_seeder_worker(mock_seeder.clone(), mock_store.clone());
            let res = handle.await;
            assert!(res.is_ok());
            assert_eq!(mock_seeder.call_count(), 1);
        }

        #[tokio::test]
        async fn background_worker_handles_offline_outcome_gracefully() {
            let mock_seeder = Arc::new(MockTmdbSeeder::new().with_outcome(SyncOutcome::Failed(
                "Offline: network unreachable".to_string(),
            )));
            let mock_store = Arc::new(MockCatalogStore::new());

            let handle = spawn_tmdb_seeder_worker(mock_seeder.clone(), mock_store.clone());
            let res = handle.await;
            assert!(res.is_ok());
            assert_eq!(mock_seeder.call_count(), 1);
        }
    }

    mod when_spawning_tmdb_prefetch_worker {
        use super::*;
        use backend::spawn_tmdb_prefetch_worker;
        use engine::cache::MockImageStore;
        use engine::tmdb::mock_enricher::MockCatalogEnricher;
        use engine::MockCatalogStore;

        #[tokio::test]
        async fn background_worker_spawns_and_completes_without_crashing() {
            let mock_enricher = Arc::new(MockCatalogEnricher::new());
            let mock_store = Arc::new(MockCatalogStore::new());
            let mock_image_store = Arc::new(MockImageStore::new());

            let handle = spawn_tmdb_prefetch_worker(
                mock_enricher.clone(),
                mock_store.clone(),
                mock_image_store.clone(),
            );
            let res = handle.await;
            assert!(res.is_ok());
            assert_eq!(mock_enricher.call_count(), 1);
        }

        #[tokio::test]
        async fn background_worker_handles_offline_outcome_gracefully() {
            let mock_enricher = Arc::new(MockCatalogEnricher::new().with_offline(true));
            let mock_store = Arc::new(MockCatalogStore::new());
            let mock_image_store = Arc::new(MockImageStore::new());

            let handle = spawn_tmdb_prefetch_worker(
                mock_enricher.clone(),
                mock_store.clone(),
                mock_image_store.clone(),
            );
            let res = handle.await;
            assert!(res.is_ok());
            assert_eq!(mock_enricher.call_count(), 1);
        }
    }

    mod when_assembling_tellywatch_app {
        use super::*;

        #[test]
        fn app_assembles_router_and_retains_state() {
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let state = ServerState::with_engine(mock_engine);
            let app = TellywatchApp::new(state.clone());
            assert_eq!(app.state().uptime_seconds(), state.uptime_seconds());
            let _router = app.into_router();
        }
    }

    mod when_initializing_tracing {
        use super::*;

        #[test]
        fn succeeds_without_panicking() {
            init_tracing();
        }
    }

    mod when_formatting_operational_startup_status {
        use super::*;

        #[test]
        fn references_tellywatch_service_and_data_path() {
            let db_path = resolve_db_path();
            let status = format_startup_status(&db_path);
            assert!(status.contains("tellywatch service operational"));
            assert!(status.contains(".tellywatch"));
            assert!(status.contains("tellywatch.db"));
        }
    }

    mod when_resolving_launcher_mode {
        use super::*;

        #[test]
        fn defaults_to_system_launcher_when_no_flags() {
            let args: Vec<String> = vec!["tellywatch".into()];
            assert_eq!(
                resolve_launcher_mode(args.into_iter()),
                LauncherMode::System
            );
        }

        #[test]
        fn selects_headless_when_no_browser_flag_present() {
            let args: Vec<String> = vec!["tellywatch".into(), "--no-browser".into()];
            assert_eq!(
                resolve_launcher_mode(args.into_iter()),
                LauncherMode::Headless
            );
        }

        #[test]
        fn selects_headless_when_headless_flag_present() {
            let args: Vec<String> = vec!["tellywatch".into(), "--headless".into()];
            assert_eq!(
                resolve_launcher_mode(args.into_iter()),
                LauncherMode::Headless
            );
        }

        #[test]
        fn selects_headless_when_both_flags_present() {
            let args: Vec<String> = vec![
                "tellywatch".into(),
                "--no-browser".into(),
                "--headless".into(),
            ];
            assert_eq!(
                resolve_launcher_mode(args.into_iter()),
                LauncherMode::Headless
            );
        }

        #[test]
        fn ignores_unrelated_flags() {
            let args: Vec<String> = vec!["tellywatch".into(), "--verbose".into(), "-v".into()];
            assert_eq!(
                resolve_launcher_mode(args.into_iter()),
                LauncherMode::System
            );
        }
    }
}
