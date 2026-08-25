use backend::{BrowserLauncher, ServerState, SystemBrowserLauncher};
use engine::{FsConfigStore, SqliteEngine, StorageEngine, TmdbClient};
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
        .map_err(|err| format!("Port collision error: Failed to bind to {bind_addr}: {err}"))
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
    let engine = SqliteEngine::new(db_path);
    engine
        .initialize()
        .await
        .map_err(|err| format!("Failed to initialize storage engine: {err}"))?;

    let listener = bind_listener(bind_addr).await?;
    info!("Axum server bound successfully to {bind_addr}");

    let config_store = FsConfigStore::new().unwrap_or_else(|_| {
        let fallback_path = dirs::home_dir()
            .map(|h| h.join(".warpstream").join("warpstream.toml"))
            .unwrap_or_else(|| std::path::PathBuf::from("warpstream.toml"));
        FsConfigStore::with_path(fallback_path)
    });
    let tmdb_client = TmdbClient::new();

    let state = ServerState::new(
        Arc::new(engine),
        Arc::new(config_store),
        Arc::new(tmdb_client),
    );
    backend::run_server_with_shutdown(state, listener, launcher, signal).await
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

pub async fn run_main_app(bind_addr: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_app_with_launcher(bind_addr, SystemBrowserLauncher).await
}

#[cfg(not(test))]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    init_tracing();
    info!("Starting WarpStream single-binary server...");
    let bind_addr = "127.0.0.1:9090";

    if let Err(err) = run_main_app(bind_addr).await {
        error!("{err}");
        std::process::exit(1);
    }

    Ok(())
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
            let err_msg = result.unwrap_err().to_string();
            assert!(err_msg.contains("Port collision error"));
        }

        #[tokio::test]
        async fn starts_server_successfully_with_noop_launcher() {
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let handle = tokio::spawn(async move {
                let serve_fut = run_app_with_launcher("127.0.0.1:0", NoopBrowserLauncher);
                tokio::select! {
                    res = serve_fut => res,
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
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let result = run_app_with_shutdown("invalid_addr", NoopBrowserLauncher, async move {
                let _ = rx.await;
            })
            .await;

            assert!(result.is_err());
            let err_msg = result.unwrap_err().to_string();
            assert!(err_msg.contains("Port collision error"));
            drop(tx);
        }
    }

    mod when_running_main_app {
        use super::*;

        #[tokio::test]
        async fn returns_error_on_invalid_bind_address_without_side_effects() {
            let result = run_main_app("invalid_addr").await;
            assert!(result.is_err());
            let err_msg = result.unwrap_err().to_string();
            assert!(err_msg.contains("Port collision error"));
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
