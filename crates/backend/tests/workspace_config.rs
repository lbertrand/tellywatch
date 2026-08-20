mod when_compiling_workspace {
    #[test]
    fn cargo_config_toml_exists_and_suppresses_future_incompat_warnings() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Failed to locate workspace root");
        let config_path = workspace_dir.join(".cargo").join("config.toml");

        assert!(
            config_path.exists(),
            ".cargo/config.toml must exist at workspace root"
        );

        let content =
            std::fs::read_to_string(&config_path).expect("Failed to read .cargo/config.toml");
        assert!(
            content.contains("[future-incompat-report]"),
            ".cargo/config.toml must contain [future-incompat-report]"
        );
        assert!(
            content.contains("frequency = \"never\""),
            ".cargo/config.toml must specify frequency = \"never\""
        );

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
            !combined.contains("proc-macro-error2"),
            "Output should not contain proc-macro-error2 warnings when frequency = 'never'"
        );
        assert!(
            !combined.contains("future-incompatible warning"),
            "Output should not contain future-incompatible warnings when frequency = 'never'"
        );
    }

    #[test]
    fn backend_defines_explicit_warpstream_binary_target() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let cargo_toml_path = manifest_dir.join("Cargo.toml");
        let content = std::fs::read_to_string(&cargo_toml_path)
            .expect("Failed to read crates/backend/Cargo.toml");

        assert!(
            content.contains("[[bin]]"),
            "crates/backend/Cargo.toml must define an explicit [[bin]] section"
        );
        assert!(
            content.contains("name = \"warpstream\""),
            "crates/backend/Cargo.toml must name the binary 'warpstream'"
        );
        assert!(
            content.contains("path = \"src/main.rs\""),
            "crates/backend/Cargo.toml must set path to 'src/main.rs'"
        );
    }

    #[test]
    fn workspace_root_defines_backend_as_default_member() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Failed to locate workspace root");
        let root_cargo_toml = workspace_dir.join("Cargo.toml");
        let content = std::fs::read_to_string(&root_cargo_toml)
            .expect("Failed to read workspace root Cargo.toml");

        assert!(
            content.contains("default-members"),
            "Root Cargo.toml must contain default-members configuration"
        );
        assert!(
            content.contains("\"crates/backend\""),
            "Root Cargo.toml default-members must include 'crates/backend'"
        );
    }

    #[test]
    fn cargo_build_bin_warpstream_produces_binary() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Failed to locate workspace root");

        let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let output = std::process::Command::new(cargo_bin)
            .arg("build")
            .arg("--bin")
            .arg("warpstream")
            .current_dir(workspace_dir)
            .output()
            .expect("Failed to execute cargo build --bin warpstream");

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "cargo build --bin warpstream should succeed, stderr: {stderr}"
        );
        let binary_path = workspace_dir
            .join("target")
            .join("debug")
            .join("warpstream");
        assert!(
            binary_path.exists(),
            "target/debug/warpstream binary must exist after building"
        );
    }

    #[test]
    fn cargo_run_without_package_flags_defaults_to_running_warpstream_binary() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        use std::sync::mpsc;
        use std::time::{Duration, Instant};

        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Failed to locate workspace root");

        let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let mut child = Command::new(cargo_bin)
            .arg("run")
            .current_dir(workspace_dir)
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
        let start = Instant::now();
        let timeout = Duration::from_secs(30);

        while start.elapsed() < timeout {
            if let Ok(line) = rx.recv_timeout(Duration::from_millis(100)) {
                captured_output.push(line.clone());
                if line.contains("target/debug/warpstream")
                    || line.contains("Starting WarpStream single-binary server")
                    || line.contains("warpstream: Axum server bound successfully")
                {
                    saw_target_binary = true;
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
            "cargo run without flags must default to executing the warpstream binary. Output received:\n{combined_log}"
        );
    }
}
