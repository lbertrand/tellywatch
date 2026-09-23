use backend::{BrowserLauncher, ServerState, SystemBrowserLauncher};
use engine::{
    FsConfigStore, LocalImageStore, SqliteEngine, StorageEngine, TmdbClient, TmdbExportSeeder,
    TmdbPrefetcher, TmdbScheduleAdapter, TmdbSeeder, TvMazeClient,
};
use std::sync::Arc;
use tokio::net::TcpListener;
#[allow(unused_imports)]
use tracing::{error, info};

pub fn resolve_db_path() -> std::path::PathBuf {
    dirs::home_dir()
        .map(|home_dir| home_dir.join(".warpstream").join("warpstream.db"))
        .unwrap_or_else(|| std::path::PathBuf::from("warpstream.db"))
}

pub async fn bind_listener(bind_addr: &str) -> Result<TcpListener, String> {
    TcpListener::bind(bind_addr)
        .await
        .map_err(|error| format!("Port collision error: Failed to bind to {bind_addr}: {error}"))
}

pub fn resolve_fallback_config_path() -> std::path::PathBuf {
    dirs::home_dir()
        .map(|home_directory| home_directory.join(".warpstream").join("warpstream.toml"))
        .unwrap_or_else(|| std::path::PathBuf::from("warpstream.toml"))
}

pub fn resolve_config_store() -> FsConfigStore {
    FsConfigStore::new()
        .unwrap_or_else(|_| FsConfigStore::with_path(resolve_fallback_config_path()))
}

pub fn resolve_image_store() -> LocalImageStore {
    LocalImageStore::new_default().unwrap_or_else(|_| {
        LocalImageStore::new(
            dirs::home_dir()
                .map(|home| home.join(".warpstream").join("cache").join("posters"))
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
    let db_path = resolve_db_path();
    let engine = Arc::new(SqliteEngine::new(db_path));
    engine
        .initialize()
        .await
        .map_err(|error| format!("Failed to initialize storage engine: {error}"))?;

    let listener = bind_listener(bind_addr).await?;
    info!("Axum server bound successfully to {bind_addr}");

    let config_store = resolve_config_store();
    let tmdb_client = TmdbClient::new();
    let tvmaze_client = Arc::new(TvMazeClient::new());
    let tmdb_adapter = Arc::new(TmdbScheduleAdapter::new());

    // Ingest/sync initial UK schedule listings from TvMazeClient into SQLite store:
    if let Err(error) = backend::sync_uk_schedule(&*tvmaze_client, &*engine).await {
        tracing::warn!("Initial TVMaze schedule ingestion warning: {error}");
    }

    // Spawn background TMDB cumulative snapshot seeder worker (Event-driven: on app boot):
    let seeder = Arc::new(TmdbExportSeeder::new());
    spawn_tmdb_seeder_worker(seeder.clone(), engine.clone());

    // Spawn background TMDB prefetch worker for top popular shows (Event-driven: on app boot):
    let image_store = Arc::new(resolve_image_store());
    let prefetcher = Arc::new(TmdbPrefetcher::new());
    spawn_tmdb_prefetch_worker(prefetcher.clone(), engine.clone(), image_store.clone());

    let state = ServerState::with_catalog(
        engine.clone(),
        engine.clone(),
        engine.clone(),
        engine.clone(),
        Arc::new(config_store),
        Arc::new(tmdb_client),
        tvmaze_client,
        tmdb_adapter,
        seeder,
    )
    .with_image_store(image_store)
    .with_catalog_enricher(prefetcher);

    backend::run_server_with_shutdown(state, listener, launcher, signal).await
}

pub async fn run_app_with_launcher<L: BrowserLauncher>(
    bind_addr: &str,
    launcher: L,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_app_with_shutdown(bind_addr, launcher, backend::shutdown_signal()).await
}

/// Spawns the background TMDB cumulative snapshot seeder worker.
pub fn spawn_tmdb_seeder_worker<S: TmdbSeeder + 'static, E: engine::CatalogStore + 'static>(
    seeder: Arc<S>,
    store: Arc<E>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        match seeder.sync_catalog(&*store, false).await {
            Ok(outcome) => {
                info!("Background TMDB catalog seeder completed with outcome: {outcome:?}");
            }
            Err(error) => {
                tracing::warn!("Background TMDB catalog seeder error: {error}");
            }
        }
    })
}

/// Spawns the background TMDB prefetch worker for top popular shows and local poster caching.
pub fn spawn_tmdb_prefetch_worker<
    P: engine::traits::CatalogEnricher + 'static,
    E: engine::CatalogStore + 'static,
    I: engine::traits::ImageCacheStore + 'static,
>(
    prefetcher: Arc<P>,
    store: Arc<E>,
    image_store: Arc<I>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        match prefetcher
            .prefetch_top_popular(&*store, &*image_store, 200)
            .await
        {
            Ok(outcome) => {
                info!(
                    "Background TMDB prefetch worker completed: enriched={}, skipped={}, throttled={}",
                    outcome.shows_enriched, outcome.skipped, outcome.is_throttled
                );
            }
            Err(error) => {
                tracing::warn!("Background TMDB prefetch worker error: {error}");
            }
        }
    })
}

pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
}

pub async fn run_main_app(bind_addr: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_app_with_launcher(bind_addr, SystemBrowserLauncher).await
}

#[cfg(not(test))]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    init_tracing();
    run_main_app("127.0.0.1:9090").await
}

#[cfg(test)]
mod tests {
    use super::*;
    use backend::NoopBrowserLauncher;

    mod when_resolving_db_path {
        use super::*;

        #[test]
        fn returns_valid_warpstream_db_path() {
            let path = resolve_db_path();
            assert!(path.to_string_lossy().contains("warpstream.db"));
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
            assert!(fallback_path.to_string_lossy().contains("warpstream.toml"));

            let _store = resolve_config_store();
        }
    }

    mod when_resolving_image_store {
        use super::*;

        #[test]
        fn returns_valid_image_store() {
            let store = resolve_image_store();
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

    mod when_initializing_tracing {
        use super::*;

        #[test]
        fn succeeds_without_panicking() {
            init_tracing();
        }
    }
}
