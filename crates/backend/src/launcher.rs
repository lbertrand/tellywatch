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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliAction {
    Run,
    Help,
    Version,
}

/// Resolves whether CLI arguments request `--help`, `--version`, or normal server execution.
pub fn resolve_cli_action<I, S>(args: I) -> CliAction
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    for arg in args {
        match arg.as_ref() {
            "-h" | "--help" => return CliAction::Help,
            "-V" | "--version" => return CliAction::Version,
            _ => {}
        }
    }
    CliAction::Run
}

/// Extracts an explicit `--port` / `-p` value from CLI arguments, if present and non-empty.
pub fn resolve_port_arg<I, S>(args: I) -> Option<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args_vec: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let mut iter = args_vec.iter();
    while let Some(arg) = iter.next() {
        let candidate = if let Some(val) = arg.strip_prefix("--port=") {
            Some(val)
        } else if let Some(val) = arg.strip_prefix("-p=") {
            Some(val)
        } else if arg == "--port" || arg == "-p" {
            iter.next().map(String::as_str)
        } else {
            None
        };

        if let Some(port) = candidate.map(str::trim).filter(|p| !p.is_empty()) {
            return Some(port.to_string());
        }
    }
    None
}

/// Formats the CLI usage/help text for `tellywatch`.
pub fn format_help_text(version: &str) -> String {
    format!(
        "tellywatch {version}
Local-first, privacy-focused TV series tracker and UK release schedule engine.

USAGE:
    tellywatch [OPTIONS]

OPTIONS:
    -p, --port <PORT>        Port to bind the local HTTP server (default: 9090)
        --no-browser         Start server without opening the system browser
        --headless           Alias for --no-browser
        --parent-pid <PID>   Exit automatically when the given parent PID terminates
    -h, --help               Print help information
    -V, --version            Print version information

ENVIRONMENT:
    PORT                     Fallback port if --port is not passed (default: 9090)
    TELLYWATCH_DB_PATH       Override SQLite database path (default: ~/.tellywatch/tellywatch.db)
    TELLYWATCH_XMLTV_URL     Override UK XMLTV EPG feed URL"
    )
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

pub fn resolve_parent_pid<I, S>(args: I) -> Option<u32>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args_vec: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let mut iter = args_vec.iter();
    while let Some(arg) = iter.next() {
        if let Some(val) = arg.strip_prefix("--parent-pid=") {
            if let Ok(pid) = val.parse::<u32>() {
                if pid > 0 {
                    return Some(pid);
                }
            }
        } else if arg == "--parent-pid" {
            if let Some(next_arg) = iter.next() {
                if let Ok(pid) = next_arg.parse::<u32>() {
                    if pid > 0 {
                        return Some(pid);
                    }
                }
            }
        }
    }
    None
}

/// Trait for inspecting the liveness of an external OS process.
pub trait ProcessLivenessChecker: Send + Sync + 'static {
    fn is_process_alive(&self, pid: u32) -> bool;
}

/// Production implementation of `ProcessLivenessChecker` using OS signal queries (`libc::kill(pid, 0)`).
#[derive(Debug, Clone, Copy, Default)]
pub struct OsProcessLivenessChecker;

impl ProcessLivenessChecker for OsProcessLivenessChecker {
    fn is_process_alive(&self, pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        #[cfg(unix)]
        {
            let res = unsafe { libc::kill(pid as libc::pid_t, 0) };
            if res == 0 {
                true
            } else {
                std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
            }
        }
        #[cfg(not(unix))]
        {
            true
        }
    }
}

/// Spawns an asynchronous background watcher that polls parent process liveness using the provided checker.
///
/// Returns a `JoinHandle<()>` that resolves when the parent process is determined to be no longer alive.
pub fn spawn_parent_death_watcher_with_checker<C>(
    parent_pid: u32,
    interval: std::time::Duration,
    checker: C,
) -> tokio::task::JoinHandle<()>
where
    C: ProcessLivenessChecker,
{
    tokio::spawn(async move {
        while checker.is_process_alive(parent_pid) {
            tokio::time::sleep(interval).await;
        }
        tracing::info!("Parent process {parent_pid} death detected");
    })
}

/// Spawns an asynchronous background watcher that polls parent process liveness using the default `OsProcessLivenessChecker`.
pub fn spawn_parent_death_watcher(
    parent_pid: u32,
    interval: std::time::Duration,
) -> tokio::task::JoinHandle<()> {
    spawn_parent_death_watcher_with_checker(parent_pid, interval, OsProcessLivenessChecker)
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
        fn browser_launcher_trait_dispatch_with_dyn() {
            let launcher: Box<dyn BrowserLauncher> = Box::new(NoopBrowserLauncher);
            assert!(launcher.open_url("http://127.0.0.1:9090").is_ok());
            let static_dispatch = NoopBrowserLauncher;
            assert!(static_dispatch.open_url("http://localhost:8080").is_ok());
        }

        #[test]
        #[allow(clippy::default_constructed_unit_structs)]
        fn noop_launcher_instantiates_default() {
            let launcher = NoopBrowserLauncher::default();
            assert_eq!(format!("{launcher:?}"), "NoopBrowserLauncher");
        }
    }

    mod when_using_system_launcher {
        use super::*;

        // Pragmatic Exclusion (Effectful OS Process): SystemBrowserLauncher::open_url executes
        // `webbrowser::open(url)` which spawns an OS desktop browser process via LaunchServices.
        // Direct invocation is excluded from automated test suites to ensure 100% headless test execution.
        // Pure trait dispatch and headless behavior are verified via NoopBrowserLauncher.

        #[test]
        #[allow(clippy::default_constructed_unit_structs)]
        fn system_launcher_instantiates_default() {
            let launcher = SystemBrowserLauncher::default();
            assert_eq!(format!("{launcher:?}"), "SystemBrowserLauncher");
        }
    }

    mod when_handling_launcher_errors {
        use super::*;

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

    mod when_resolving_parent_pid {
        use super::*;

        #[test]
        fn returns_none_when_parent_pid_flag_is_absent() {
            let args = vec!["tellywatch", "--no-browser"];
            assert_eq!(resolve_parent_pid(args), None);
        }

        #[test]
        fn parses_space_separated_parent_pid() {
            let args = vec!["tellywatch", "--parent-pid", "12345"];
            assert_eq!(resolve_parent_pid(args), Some(12345));
        }

        #[test]
        fn parses_equal_separated_parent_pid() {
            let args = vec!["tellywatch", "--parent-pid=54321"];
            assert_eq!(resolve_parent_pid(args), Some(54321));
        }

        #[test]
        fn returns_none_when_flag_is_last_argument_without_value() {
            let args = vec!["tellywatch", "--parent-pid"];
            assert_eq!(resolve_parent_pid(args), None);
        }

        #[test]
        fn returns_none_when_value_is_not_a_valid_positive_number() {
            assert_eq!(
                resolve_parent_pid(vec!["tellywatch", "--parent-pid", "invalid"]),
                None
            );
            assert_eq!(
                resolve_parent_pid(vec!["tellywatch", "--parent-pid", "0"]),
                None
            );
            assert_eq!(
                resolve_parent_pid(vec!["tellywatch", "--parent-pid=-5"]),
                None
            );
        }
    }

    mod when_checking_process_liveness {
        use super::*;

        #[test]
        fn reports_current_process_as_alive() {
            let checker = OsProcessLivenessChecker;
            let current_pid = std::process::id();
            assert!(checker.is_process_alive(current_pid));
        }

        #[test]
        fn reports_pid_zero_as_not_alive() {
            let checker = OsProcessLivenessChecker;
            assert!(!checker.is_process_alive(0));
        }

        #[test]
        fn reports_non_existent_pid_as_not_alive() {
            let checker = OsProcessLivenessChecker;
            // 4_194_304 is beyond max pid on Linux/macOS
            assert!(!checker.is_process_alive(4_000_000));
        }
    }

    mod when_spawning_parent_death_watcher {
        use super::*;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        use std::time::Duration;

        struct TestLivenessChecker {
            alive: Arc<AtomicBool>,
        }

        impl ProcessLivenessChecker for TestLivenessChecker {
            fn is_process_alive(&self, _pid: u32) -> bool {
                self.alive.load(Ordering::SeqCst)
            }
        }

        #[tokio::test]
        async fn completes_immediately_when_parent_is_already_dead() {
            let checker = TestLivenessChecker {
                alive: Arc::new(AtomicBool::new(false)),
            };
            let handle =
                spawn_parent_death_watcher_with_checker(1234, Duration::from_millis(10), checker);
            let result = tokio::time::timeout(Duration::from_millis(500), handle).await;
            assert!(result.is_ok());
        }

        #[tokio::test]
        async fn completes_when_parent_process_transitions_to_dead() {
            let alive_flag = Arc::new(AtomicBool::new(true));
            let checker = TestLivenessChecker {
                alive: alive_flag.clone(),
            };
            let handle =
                spawn_parent_death_watcher_with_checker(1234, Duration::from_millis(10), checker);

            tokio::time::sleep(Duration::from_millis(30)).await;
            alive_flag.store(false, Ordering::SeqCst);

            let result = tokio::time::timeout(Duration::from_millis(500), handle).await;
            assert!(result.is_ok());
        }

        #[tokio::test]
        async fn default_watcher_completes_for_dead_parent_pid() {
            let handle = spawn_parent_death_watcher(4_000_000, Duration::from_millis(10));
            let result = tokio::time::timeout(Duration::from_millis(500), handle).await;
            assert!(result.is_ok());
        }
    }

    mod when_resolving_cli_action {
        use super::*;

        #[test]
        fn defaults_to_run_without_help_or_version() {
            assert_eq!(
                resolve_cli_action(["tellywatch", "--no-browser", "--port", "9090"]),
                CliAction::Run
            );
        }

        #[test]
        fn detects_help_flags() {
            assert_eq!(resolve_cli_action(["tellywatch", "-h"]), CliAction::Help);
            assert_eq!(
                resolve_cli_action(["tellywatch", "--help"]),
                CliAction::Help
            );
        }

        #[test]
        fn detects_version_flags() {
            assert_eq!(resolve_cli_action(["tellywatch", "-V"]), CliAction::Version);
            assert_eq!(
                resolve_cli_action(["tellywatch", "--version"]),
                CliAction::Version
            );
        }
    }

    mod when_resolving_port_arg {
        use super::*;

        #[test]
        fn returns_none_when_port_absent() {
            assert_eq!(resolve_port_arg(["tellywatch", "--no-browser"]), None);
        }

        #[test]
        fn parses_space_and_equals_forms() {
            assert_eq!(
                resolve_port_arg(["tellywatch", "--port", "8080"]),
                Some("8080".to_string())
            );
            assert_eq!(
                resolve_port_arg(["tellywatch", "--port=8081"]),
                Some("8081".to_string())
            );
            assert_eq!(
                resolve_port_arg(["tellywatch", "-p", "3000"]),
                Some("3000".to_string())
            );
            assert_eq!(
                resolve_port_arg(["tellywatch", "-p=3001"]),
                Some("3001".to_string())
            );
        }

        #[test]
        fn ignores_empty_or_missing_port_values() {
            assert_eq!(resolve_port_arg(["tellywatch", "--port"]), None);
            assert_eq!(resolve_port_arg(["tellywatch", "--port="]), None);
            assert_eq!(resolve_port_arg(["tellywatch", "-p", "   "]), None);
        }
    }

    mod when_formatting_help_text {
        use super::*;

        #[test]
        fn includes_version_flags_and_env_vars() {
            let text = format_help_text("0.1.0");
            assert!(text.contains("tellywatch 0.1.0"));
            assert!(text.contains("--port <PORT>"));
            assert!(text.contains("--no-browser"));
            assert!(text.contains("TELLYWATCH_DB_PATH"));
            assert!(text.contains("TELLYWATCH_XMLTV_URL"));
        }
    }
}
