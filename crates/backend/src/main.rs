use backend::{run_server, BrowserLauncher, ServerState, SystemBrowserLauncher};
use engine::{SqliteEngine, StorageEngine};
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::{error, info};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    info!("Starting WarpStream single-binary server...");

    let db_path = dirs::home_dir()
        .map(|h| h.join(".warpstream").join("warpstream.db"))
        .unwrap_or_else(|| std::path::PathBuf::from("warpstream.db"));

    let engine = SqliteEngine::new(db_path);
    if let Err(err) = engine.initialize().await {
        error!("Failed to initialize storage engine: {err}");
        std::process::exit(1);
    }

    let port = 9090;
    let bind_addr = format!("127.0.0.1:{port}");

    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(err) => {
            error!("Port collision error: Failed to bind to {bind_addr}: {err}");
            std::process::exit(1);
        }
    };

    info!("Axum server bound successfully to {bind_addr}");

    let state = ServerState::new(Arc::new(engine));

    if std::env::var("NO_BROWSER").is_err() {
        let launcher = SystemBrowserLauncher;
        let url = format!("http://{bind_addr}");
        if let Err(err) = launcher.open_url(&url) {
            tracing::warn!("Failed to open system browser: {err}");
        }
    }

    run_server(state, listener).await
}
