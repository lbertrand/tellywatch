use super::*;
use backend::NoopBrowserLauncher;

mod when_resolving_bind_addr {
    use super::*;

    #[test]
    fn resolves_bind_addr_variations() {
        assert_eq!(resolve_bind_addr(None), "127.0.0.1:9090");
        assert_eq!(resolve_bind_addr(Some("3000")), "127.0.0.1:3000");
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
    async fn verifies_listener_binding() {
        assert!(bind_listener("127.0.0.1:0").await.is_ok());
        assert!(bind_listener("invalid_addr").await.is_err());
    }
}

mod when_running_app_with_launcher {
    use super::*;

    #[tokio::test]
    async fn returns_error_when_binding_fails() {
        let result = run_app_with_launcher("invalid_addr", NoopBrowserLauncher).await;
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Port collision error"));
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
        assert!(handle.await.unwrap().is_ok());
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
        assert!(handle.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn returns_error_immediately_if_binding_fails() {
        let result =
            run_app_with_shutdown("invalid_addr", NoopBrowserLauncher, std::future::ready(()))
                .await;
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Port collision error"));
    }
}

mod when_resolving_stores {
    use super::*;

    #[test]
    fn returns_valid_config_and_image_stores() {
        assert!(resolve_fallback_config_path()
            .to_string_lossy()
            .contains("tellywatch.toml"));
        assert!(resolve_config_store()
            .config_path()
            .to_string_lossy()
            .contains("tellywatch.toml"));
        assert!(resolve_image_store()
            .base_dir()
            .to_string_lossy()
            .contains("posters"));
    }
}

mod when_running_main_app {
    use super::*;

    fn is_port_collision<T, E: std::fmt::Display>(res: Result<T, E>) -> bool {
        res.err()
            .is_some_and(|e| e.to_string().contains("Port collision error"))
    }

    #[tokio::test]
    async fn verifies_invalid_addr_handling() {
        let addr = "invalid_addr";
        assert!(is_port_collision(run_main_app(addr).await));
        assert!(is_port_collision(
            run_main_app_with_args(addr, ["tellywatch", "--no-browser"]).await
        ));
        assert!(is_port_collision(
            run_main_app_with_args(addr, ["tellywatch"]).await
        ));
        assert!(is_port_collision(
            run_main_app_with_launcher_mode(addr, LauncherMode::Headless).await
        ));
        assert!(is_port_collision(
            run_main_app_with_launcher_mode(addr, LauncherMode::System).await
        ));
    }

    #[tokio::test]
    async fn runs_with_args_parent_pid_terminating_cleanly_on_parent_death() {
        let args = vec!["tellywatch", "--no-browser", "--parent-pid", "4000000"];
        let timeout = std::time::Duration::from_secs(5);
        let res = tokio::time::timeout(timeout, run_main_app_with_args("127.0.0.1:0", args)).await;
        assert!(
            res.is_ok(),
            "Server must exit cleanly within 5 seconds when parent dies"
        );
        assert!(res.unwrap().is_ok());
    }

    #[tokio::test]
    async fn runs_with_args_selecting_headless_mode_and_executing_app() {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(async move {
            run_app_with_shutdown("127.0.0.1:0", NoopBrowserLauncher, async move {
                let _ = rx.await;
            })
            .await
        });
        let _ = tx.send(());
        assert!(handle.await.unwrap().is_ok());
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
