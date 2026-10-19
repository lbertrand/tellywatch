//! Desktop system browser launcher abstraction and test doubles.

use std::sync::{Arc, Mutex};

/// Trait defining system browser URL opening capabilities.
pub trait BrowserLauncher: Send + Sync + 'static {
    /// Launches the given URL in the default browser.
    fn open_url(&self, url: &str) -> Result<(), String>;
}

/// Default system browser launcher using `webbrowser` on native and `window.open` on WASM.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemBrowserLauncher;

impl BrowserLauncher for SystemBrowserLauncher {
    fn open_url(&self, url: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(window) = leptos::web_sys::window() {
                window
                    .open_with_url_and_target(url, "_blank")
                    .map(|_| ())
                    .map_err(|e| format!("Failed to open window: {e:?}"))
            } else {
                Err("No window object available".into())
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            webbrowser::open(url).map(|_| ()).map_err(|e| e.to_string())
        }
    }
}

/// Test double capturing URLs dispatched to the browser launcher.
#[derive(Default, Debug, Clone)]
pub struct MockBrowserLauncher {
    opened_urls: Arc<Mutex<Vec<String>>>,
}

impl MockBrowserLauncher {
    /// Creates a new empty `MockBrowserLauncher`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a snapshot of URLs that were opened through this launcher.
    pub fn opened_urls(&self) -> Vec<String> {
        self.opened_urls.lock().unwrap().clone()
    }
}

impl BrowserLauncher for MockBrowserLauncher {
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.opened_urls.lock().unwrap().push(url.to_string());
        Ok(())
    }
}
