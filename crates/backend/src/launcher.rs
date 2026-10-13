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
        webbrowser::open(url).map_err(|error| LauncherError::OpenFailed(error.to_string()))?;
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
            let launcher_error = LauncherError::OpenFailed("test failure".into());
            assert_eq!(
                launcher_error.to_string(),
                "Failed to open browser: test failure"
            );
            assert_eq!(
                launcher_error,
                LauncherError::OpenFailed("test failure".into())
            );
        }

        #[test]
        fn system_launcher_instantiates_default() {
            let launcher = SystemBrowserLauncher;
            let cloned = launcher;
            let _ = format!("{cloned:?}");
        }

        // Pragmatic Exclusion (Effectful OS Process): SystemBrowserLauncher::open_url executes
        // `webbrowser::open(url)` which spawns an OS desktop browser process via LaunchServices.
        // Direct invocation is excluded from automated test suites to ensure 100% headless test execution.
        // Pure trait dispatch and headless behavior are verified via NoopBrowserLauncher.

        #[test]
        #[allow(clippy::default_constructed_unit_structs)]
        fn noop_launcher_instantiates_default() {
            let launcher = NoopBrowserLauncher::default();
            let cloned = launcher;
            let _ = format!("{cloned:?}");
        }

        #[test]
        #[allow(clippy::default_constructed_unit_structs)]
        fn system_launcher_implements_default_and_debug() {
            let launcher = SystemBrowserLauncher::default();
            let cloned = launcher;
            let _ = format!("{cloned:?}");
        }

        #[test]
        fn launcher_error_equality_and_cloning() {
            let error_a = LauncherError::OpenFailed("network issue".into());
            let error_b = LauncherError::OpenFailed("network issue".into());
            let error_c = LauncherError::OpenFailed("different".into());

            assert_eq!(error_a, error_b);
            assert_ne!(error_a, error_c);
            assert_eq!(format!("{error_a:?}"), "OpenFailed(\"network issue\")");
        }

        #[test]
        fn launcher_error_implements_std_error() {
            let error = LauncherError::OpenFailed("io error".into());
            let std_err: &dyn std::error::Error = &error;
            assert_eq!(format!("{std_err}"), "Failed to open browser: io error");
            assert!(std_err.source().is_none());
        }

        #[test]
        fn browser_launcher_trait_dispatch_with_dyn() {
            let launcher: Box<dyn BrowserLauncher> = Box::new(NoopBrowserLauncher);
            assert!(launcher.open_url("http://127.0.0.1:9090").is_ok());
            let static_dispatch = NoopBrowserLauncher;
            assert!(static_dispatch.open_url("http://localhost:8080").is_ok());
        }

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
