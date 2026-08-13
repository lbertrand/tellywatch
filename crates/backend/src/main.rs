use backend::{run_server_with_launcher, BrowserLauncher, ServerState, SystemBrowserLauncher};
use engine::{SqliteEngine, StorageEngine};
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

pub async fn run_app_with_launcher<L: BrowserLauncher>(
    bind_addr: &str,
    launcher: L,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let db_path = resolve_db_path();
    let engine = SqliteEngine::new(db_path);
    engine
        .initialize()
        .await
        .map_err(|err| format!("Failed to initialize storage engine: {err}"))?;

    let listener = bind_listener(bind_addr).await?;
    info!("Axum server bound successfully to {bind_addr}");

    let state = ServerState::new(Arc::new(engine));
    run_server_with_launcher(state, listener, launcher).await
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

    #[test]
    fn test_resolve_db_path_returns_valid_path() {
        let path = resolve_db_path();
        assert!(path.to_string_lossy().contains("warpstream.db"));
    }

    #[tokio::test]
    async fn test_bind_listener_success() {
        let listener_result = bind_listener("127.0.0.1:0").await;
        assert!(listener_result.is_ok());
    }

    #[tokio::test]
    async fn test_bind_listener_invalid_address() {
        let listener_result = bind_listener("invalid_addr").await;
        assert!(listener_result.is_err());
    }

    #[tokio::test]
    async fn test_run_app_with_noop_launcher() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_main.db");
        let engine = SqliteEngine::new(db_path);
        engine.initialize().await.unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = ServerState::new(Arc::new(engine));

        let server_handle = tokio::spawn(async move {
            run_server_with_launcher(state, listener, NoopBrowserLauncher).await
        });

        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        stream
            .write_all(
                b"GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();

        let mut response_bytes = Vec::new();
        stream.read_to_end(&mut response_bytes).await.unwrap();
        let response_str = String::from_utf8_lossy(&response_bytes);

        assert!(response_str.contains("200 OK"));
        server_handle.abort();
    }

    #[tokio::test]
    async fn test_run_app_with_launcher_invalid_bind() {
        let result = run_app_with_launcher("invalid_addr", NoopBrowserLauncher).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_full_run_app_with_launcher() {
        let server_handle =
            tokio::spawn(
                async move { run_app_with_launcher("127.0.0.1:0", NoopBrowserLauncher).await },
            );

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        server_handle.abort();
    }

    #[test]
    fn test_init_tracing_executes() {
        init_tracing();
    }

    #[tokio::test]
    async fn test_run_main_app_executes() {
        let server_handle = tokio::spawn(async move { run_main_app("127.0.0.1:0").await });

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        server_handle.abort();
    }
}
