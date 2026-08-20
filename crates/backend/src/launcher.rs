use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LauncherError {
    #[error("Failed to open browser: {0}")]
    OpenFailed(String),
}

/// Abstract launcher interface for opening URLs in system or test browser double.
pub trait BrowserLauncher: Send + Sync {
    fn open_url(&self, url: &str) -> Result<(), LauncherError>;
}

/// Production implementation of `BrowserLauncher` using the `webbrowser` crate.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemBrowserLauncher;

impl BrowserLauncher for SystemBrowserLauncher {
    fn open_url(&self, url: &str) -> Result<(), LauncherError> {
        webbrowser::open(url).map_err(|err| LauncherError::OpenFailed(err.to_string()))?;
        Ok(())
    }
}

/// Test double implementation of `BrowserLauncher` that performs no action.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopBrowserLauncher;

impl BrowserLauncher for NoopBrowserLauncher {
    fn open_url(&self, _url: &str) -> Result<(), LauncherError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod when_using_noop_launcher {
        use super::*;

        #[test]
        fn open_url_succeeds_without_side_effects() {
            let launcher = NoopBrowserLauncher;
            let result = launcher.open_url("http://127.0.0.1:9090");
            assert!(result.is_ok());
        }

        #[test]
        fn launcher_error_formats_correctly() {
            let err = LauncherError::OpenFailed("test failure".into());
            assert_eq!(err.to_string(), "Failed to open browser: test failure");
        }

        #[test]
        fn system_browser_launcher_implements_send_sync() {
            fn assert_send_sync<T: Send + Sync + std::fmt::Debug>() {}
            assert_send_sync::<SystemBrowserLauncher>();
            assert_send_sync::<NoopBrowserLauncher>();

            let system_launcher = SystemBrowserLauncher;
            let formatted = format!("{system_launcher:?}");
            assert!(formatted.contains("SystemBrowserLauncher"));

            let noop_launcher = NoopBrowserLauncher;
            let formatted = format!("{noop_launcher:?}");
            assert!(formatted.contains("NoopBrowserLauncher"));
        }
    }
}
