mod when_compiling_workspace {
    #[test]
    fn cargo_config_toml_exists_and_suppresses_future_incompat_warnings() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Failed to locate workspace root");

        let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let output = std::process::Command::new(cargo_bin)
            .arg("check")
            .arg("--workspace")
            .current_dir(workspace_dir)
            .output()
            .expect("Failed to execute cargo check");

        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let combined = format!("{stdout}\n{stderr}");

        assert!(
            output.status.success(),
            "cargo check should execute successfully, stderr: {stderr}"
        );
        assert!(
            !combined.contains("rejected by a future version of Rust: proc-macro-error2")
                && !combined.contains("the following packages contain code that will be rejected by a future version of Rust")
                && !combined.contains("cargo report future-incompatibilities"),
            "Output should not contain proc-macro-error2 future-incompatibility reports when frequency = 'never'"
        );
        assert!(
            !combined.contains("future-incompatible warning"),
            "Output should not contain future-incompatible warnings when frequency = 'never'"
        );
    }

    #[test]
    fn cargo_build_bin_tellywatch_produces_binary() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Failed to locate workspace root");

        let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let output = std::process::Command::new(cargo_bin)
            .arg("build")
            .arg("--bin")
            .arg("tellywatch")
            .current_dir(workspace_dir)
            .output()
            .expect("Failed to execute cargo build --bin tellywatch");

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "cargo build --bin tellywatch should succeed, stderr: {stderr}"
        );
        let binary_path = workspace_dir
            .join("target")
            .join("debug")
            .join("tellywatch");
        assert!(
            binary_path.exists(),
            "target/debug/tellywatch binary must exist after building"
        );
    }

    #[test]
    fn cargo_run_without_package_flags_defaults_to_running_tellywatch_binary() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        use std::sync::mpsc;
        use std::time::{Duration, Instant};

        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Failed to locate workspace root");

        let temp_dir = tempfile::tempdir().expect("Failed to create temp dir");
        let temp_db_path = temp_dir.path().join(".tellywatch").join("tellywatch.db");

        let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let mut child = Command::new(cargo_bin)
            .arg("run")
            .current_dir(workspace_dir)
            .env("TELLYWATCH_DB_PATH", &temp_db_path)
            .env("PORT", "0")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("Failed to spawn cargo run");

        let stderr = child.stderr.take().expect("Failed to capture stderr");
        let stdout = child.stdout.take().expect("Failed to capture stdout");

        let (tx, rx) = mpsc::channel();
        let tx_stderr = tx.clone();

        let stderr_handle = std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx_stderr.send(line);
            }
        });

        let stdout_handle = std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });

        let mut captured_output = Vec::new();
        let mut saw_target_binary = false;
        let mut saw_startup_path_log = false;
        let start = Instant::now();
        let timeout = Duration::from_secs(120);

        while start.elapsed() < timeout {
            if let Ok(line) = rx.recv_timeout(Duration::from_millis(100)) {
                captured_output.push(line.clone());
                if line.contains("target/debug/tellywatch")
                    || line.contains("Starting tellywatch single-binary server")
                    || line.contains("Port collision error")
                {
                    saw_target_binary = true;
                }
                if (line.contains("tellywatch service operational; storage at")
                    || line.contains("SQLite storage engine initialized with WAL mode path="))
                    && line.contains(".tellywatch")
                {
                    saw_startup_path_log = true;
                }
                if saw_target_binary && saw_startup_path_log {
                    break;
                }
            }
        }

        let _ = child.kill();
        let _ = child.wait();
        let _ = stderr_handle.join();
        let _ = stdout_handle.join();

        let combined_log = captured_output.join("\n");
        assert!(
            saw_target_binary,
            "cargo run without flags must default to executing the tellywatch binary. Output received:\n{combined_log}"
        );
        assert!(
            saw_startup_path_log,
            "cargo run must log startup status referencing the tellywatch service name and ~/.tellywatch/ path. Output received:\n{combined_log}"
        );
    }

    #[test]
    fn playwright_config_allocates_ports_3100_to_3200_and_passes_parent_pid() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Failed to locate workspace root");

        let config_path = workspace_dir.join("playwright.config.ts");
        let content = std::fs::read_to_string(&config_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", config_path.display()));

        assert!(
            content.contains("resolveAvailablePort(3100)")
                || content.contains("preferredPort = 3100"),
            "playwright.config.ts must configure resolveAvailablePort with base port 3100"
        );
        assert!(
            content.contains("--parent-pid $PPID"),
            "playwright.config.ts webServer command must pass '--parent-pid $PPID'"
        );
    }
}
