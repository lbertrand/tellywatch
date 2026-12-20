use backend::{
    resolve_launcher_mode, resolve_parent_pid, spawn_daily_sync_runner, spawn_parent_death_watcher,
    spawn_worker_coordinator, BrowserLauncher, CloudBackupCoordinator, DailySyncService,
    LauncherMode, NoopBrowserLauncher, ServerState, SystemBrowserLauncher, TellywatchApp,
    WorkerCoordinator,
};
use engine::{
    ConfigStore, FsConfigStore, GoogleDriveClient, SqliteEngine, StorageEngine, TmdbClient,
    TmdbExportSeeder, TmdbPrefetcher, TmdbScheduleAdapter, TrendingProvider, TvMazeClient,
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
    #[cfg(test)]
    {
        if let Some(path) = std::env::var_os("TELLYWATCH_DB_PATH") {
            if !path.is_empty() {
                return std::path::PathBuf::from(path);
            }
        }
        let test_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-dirs/.tellywatch");
        let _ = std::fs::create_dir_all(&test_dir);
        let pid = std::process::id();
        let tid = format!("{:?}", std::thread::current().id());
        let clean_tid: String = tid.chars().filter(|c| c.is_alphanumeric()).collect();
        test_dir.join(format!("tellywatch_{pid}_{clean_tid}_tellywatch.db"))
    }
    #[cfg(not(test))]
    {
        db_path_from_override(std::env::var_os("TELLYWATCH_DB_PATH"))
    }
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

pub async fn run_app_with_shutdown<L: BrowserLauncher, F>(
    bind_addr: &str,
    launcher: L,
    signal: F,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let listener = bind_listener(bind_addr).await?;
    let bound_port = listener
        .local_addr()
        .map(|addr| addr.port())
        .unwrap_or(9090);
    let db_path = resolve_db_path();

    info!("Starting tellywatch single-binary server");
    info!("{}", format_startup_status(&db_path));
    info!("tellywatch: Axum server bound successfully to {bind_addr}");

    let engine = Arc::new(SqliteEngine::new(db_path.clone()));
    engine
        .initialize()
        .await
        .map_err(|error| format!("Failed to initialize storage engine: {error}"))?;

    let config_store = Arc::new(resolve_config_store());
    let tmdb_api_key = config_store.get_tmdb_api_key().await.ok().flatten();
    let tmdb_client = Arc::new(TmdbClient::new().with_config_store(config_store.clone()));
    let tvmaze_client = Arc::new(
        TvMazeClient::new()
            .with_catalog_store(engine.clone())
            .with_lookahead_days(14)
            .with_web_schedule(true)
            .with_request_delay(std::time::Duration::from_millis(150)),
    );
    let tmdb_adapter = Arc::new(TmdbScheduleAdapter::new());
    let epg_client = Arc::new(engine::XmltvEpgClient::new());

    // Non-blocking startup sync for TVMaze UK linear + web schedule (14-day window):
    let region = config_store
        .get_region()
        .await
        .unwrap_or_else(|_| "GB".to_string());
    let tvmaze_startup = tvmaze_client.clone();
    let engine_tvmaze_startup = engine.clone();
    let region_tvmaze_startup = region.clone();
    tokio::spawn(async move {
        match backend::sync_uk_schedule(
            &*tvmaze_startup,
            &*engine_tvmaze_startup,
            &*engine_tvmaze_startup,
            &region_tvmaze_startup,
        )
        .await
        {
            Ok(count) => {
                tracing::info!("Initial TVMaze UK schedule sync ready: {count} item(s) synced");
            }
            Err(error) => {
                tracing::warn!("Initial TVMaze schedule ingestion warning: {error}");
            }
        }
    });

    // Non-blocking startup sync for UK XMLTV EPG (respects 24h cooldown):
    let epg_client_startup = epg_client.clone();
    let engine_startup = engine.clone();
    let config_store_startup = config_store.clone();
    let region_startup = region.clone();
    tokio::spawn(async move {
        match backend::sync_uk_epg(
            &epg_client_startup,
            &*engine_startup,
            &*config_store_startup,
            &region_startup,
            false,
        )
        .await
        {
            Ok(count) if count > 0 => {
                tracing::info!("Initial UK XMLTV EPG sync ready: {count} programmes cached");
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!("Initial UK XMLTV EPG sync warning: {error}");
            }
        }
    });

    // Spawn background TMDB cumulative snapshot seeder worker followed by WorkerCoordinator:
    let seeder = Arc::new(TmdbExportSeeder::new());
    let prefetch_concurrency = config_store
        .get_prefetch_concurrency()
        .await
        .ok()
        .flatten()
        .unwrap_or(16);

    let mut meta_prefetcher = TmdbPrefetcher::new()
        .with_config_store(config_store.clone())
        .with_concurrency(prefetch_concurrency)
        .with_rate_limit_delay(std::time::Duration::from_millis(0));
    if let Some(ref key) = tmdb_api_key {
        meta_prefetcher = meta_prefetcher.with_api_key(key);
    }
    let meta_prefetcher = Arc::new(meta_prefetcher);

    tracing::info!("TMDB worker pool configured: worker_concurrency={prefetch_concurrency}");

    let stats_cache = Arc::new(tokio::sync::RwLock::new(None));
    let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(1024);

    let coordinator = Arc::new(
        WorkerCoordinator::new(
            engine.clone(),
            engine.clone(),
            tmdb_client.clone(),
            priority_rx,
        )
        .with_queue_store(engine.clone())
        .with_watchlist_store(engine.clone())
        .with_changes_client(tmdb_client.changes_client())
        .with_worker_concurrency(prefetch_concurrency)
        .with_delta_sweeper_enabled(false),
    );

    let google_drive_client = Arc::new(GoogleDriveClient::from_env());
    let backup_coordinator = Arc::new(
        CloudBackupCoordinator::new(engine.clone(), google_drive_client, config_store.clone())
            .with_worker_coordinator(coordinator.clone())
            .with_stats_cache(stats_cache.clone()),
    );

    // Initialize unified DailySyncService encompassing the 3 daily tasks + Tier 2 post-sync snapshot:
    let trending_provider =
        Arc::new(TrendingProvider::new().with_config_store(config_store.clone()));
    let (sync_service, trigger_rx) = DailySyncService::new(
        seeder.clone(),
        engine.clone(),
        engine.clone(),
        Arc::new(tmdb_client.changes_client()),
        trending_provider.clone(),
        engine.clone(),
    );
    let sync_service = Arc::new(
        sync_service
            .with_queue_store(engine.clone())
            .with_watchlist_store(engine.clone())
            .with_provider_sync(config_store.clone(), tmdb_adapter.clone(), engine.clone())
            .with_schedule_sync(tvmaze_client.clone(), engine.clone())
            .with_epg_sync(epg_client.clone(), engine.clone())
            .with_season_watch_provider_sync(tmdb_client.clone(), engine.clone())
            .with_backup_coordinator(backup_coordinator.clone()),
    );

    let mut state = ServerState::with_catalog(
        engine.clone(),
        engine.clone(),
        engine.clone(),
        engine.clone(),
        config_store.clone(),
        tmdb_client.clone(),
        tvmaze_client,
        tmdb_adapter,
        sync_service.clone(),
    )
    .with_watchlist_store(engine.clone())
    .with_show_detail_store(engine.clone())
    .with_dashboard_store(engine.clone())
    .with_queue_store(engine.clone())
    .with_catalog_enricher(meta_prefetcher.clone())
    .with_priority_tx(priority_tx)
    .with_coordinator(coordinator.clone())
    .with_backup_coordinator(backup_coordinator.clone())
    .with_epg_store(engine.clone())
    .with_epg_client(epg_client)
    .with_watch_provider_cache(engine.clone())
    .with_tmdb_client(tmdb_client)
    .with_bound_port(bound_port);
    state.stats_cache = stats_cache;

    let coordinator_to_spawn = coordinator.clone();
    let coordinator_shutdown = coordinator.clone();
    let backup_to_spawn = backup_coordinator.clone();
    let sync_service_to_spawn = sync_service.clone();
    tokio::spawn(async move {
        spawn_worker_coordinator((*coordinator_to_spawn).clone());
        backup_to_spawn.spawn_debounce_worker(coordinator_to_spawn.shutdown_receiver());
        spawn_daily_sync_runner(
            sync_service_to_spawn,
            std::time::Duration::from_secs(3600 * 24),
            trigger_rx,
            coordinator_to_spawn.shutdown_receiver(),
        );
    });

    let app = TellywatchApp::new(state);
    info!("TellywatchApp assembled successfully with state and routes");

    backend::run_server_with_shutdown(app.state, listener, launcher, async move {
        signal.await;
        coordinator_shutdown.shutdown();
    })
    .await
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

pub async fn run_main_app_with_launcher_mode_and_signal<F>(
    bind_addr: &str,
    mode: LauncherMode,
    signal: F,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    match mode {
        LauncherMode::System => {
            run_app_with_shutdown(bind_addr, SystemBrowserLauncher, signal).await
        }
        LauncherMode::Headless => {
            run_app_with_shutdown(bind_addr, NoopBrowserLauncher, signal).await
        }
    }
}

pub async fn run_main_app_with_launcher_mode(
    bind_addr: &str,
    mode: LauncherMode,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_main_app_with_launcher_mode_and_signal(bind_addr, mode, backend::shutdown_signal()).await
}

pub async fn run_main_app_with_args<I, S>(
    bind_addr: &str,
    args: I,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args_vec: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let mode = resolve_launcher_mode(&args_vec);
    let parent_pid = resolve_parent_pid(&args_vec);

    if let Some(pid) = parent_pid {
        let watcher = spawn_parent_death_watcher(pid, std::time::Duration::from_millis(500));
        let signal = async move {
            tokio::select! {
                _ = backend::shutdown_signal() => {},
                _ = watcher => {
                    tracing::info!("Parent process {pid} terminated; triggering graceful shutdown");
                }
            }
        };
        run_main_app_with_launcher_mode_and_signal(bind_addr, mode, signal).await
    } else {
        run_main_app_with_launcher_mode(bind_addr, mode).await
    }
}

pub async fn run_main_app(bind_addr: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_main_app_with_args(bind_addr, std::env::args()).await
}

#[cfg(not(test))]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().collect();
    match backend::resolve_cli_action(&args) {
        backend::CliAction::Help => {
            println!("{}", backend::format_help_text(env!("CARGO_PKG_VERSION")));
            return Ok(());
        }
        backend::CliAction::Version => {
            println!("tellywatch {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        backend::CliAction::Run => {}
    }

    init_tracing();
    let port = backend::resolve_port_arg(&args).or_else(|| std::env::var("PORT").ok());
    run_main_app_with_args(&resolve_bind_addr(port.as_deref()), args).await
}

#[cfg(test)]
mod main_tests;
