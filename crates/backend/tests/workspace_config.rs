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
}
