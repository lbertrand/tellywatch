use std::path::PathBuf;

#[test]
fn project_documentation_consistency() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_dir = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("Failed to locate workspace root");

    let doc_files = [
        ("README.md", workspace_dir.join("README.md")),
        ("docs/prd.md", workspace_dir.join("docs").join("prd.md")),
        ("docs/ard.md", workspace_dir.join("docs").join("ard.md")),
        (
            "forge/registry/vision.md",
            workspace_dir
                .join("forge")
                .join("registry")
                .join("vision.md"),
        ),
    ];

    for (name, path) in &doc_files {
        assert!(path.exists(), "Documentation file {name} must exist");
        let content =
            std::fs::read_to_string(path).unwrap_or_else(|e| panic!("Failed to read {name}: {e}"));

        // EARS Ubiquitous & BDD: Must reference TellyWatch and tellywatch commands/paths
        assert!(
            content.contains("TellyWatch"),
            "{name} must reference 'TellyWatch'"
        );
        assert!(
            content.contains("tellywatch"),
            "{name} must reference 'tellywatch'"
        );

        // EARS Unwanted: No occurrence of "warpstream" (case-insensitive)
        let lower = content.to_lowercase();
        assert!(
            !lower.contains("warpstream"),
            "{name} must not contain 'warpstream' (case-insensitive)"
        );
    }

    // Specific asset & path checks for README.md
    let readme = std::fs::read_to_string(workspace_dir.join("README.md")).unwrap();
    assert!(
        readme.contains("docs/assets/tellywatch-logo.png"),
        "README.md must reference tellywatch-logo.png"
    );
    assert!(
        readme.contains("~/.tellywatch/tellywatch.db"),
        "README.md must reference ~/.tellywatch/tellywatch.db"
    );
    assert!(
        readme.contains("~/.tellywatch/tellywatch.toml"),
        "README.md must reference ~/.tellywatch/tellywatch.toml"
    );
    assert!(
        readme.contains("cargo run --bin tellywatch"),
        "README.md must contain explicit CLI invocation example 'cargo run --bin tellywatch'"
    );

    // Specific path checks for docs/prd.md
    let prd = std::fs::read_to_string(workspace_dir.join("docs").join("prd.md")).unwrap();
    assert!(
        prd.contains("~/.tellywatch/tellywatch.db"),
        "docs/prd.md must reference ~/.tellywatch/tellywatch.db"
    );
    assert!(
        prd.contains("~/.tellywatch/tellywatch.toml"),
        "docs/prd.md must reference ~/.tellywatch/tellywatch.toml"
    );

    // Specific path checks for docs/ard.md
    let ard = std::fs::read_to_string(workspace_dir.join("docs").join("ard.md")).unwrap();
    assert!(
        ard.contains("~/.tellywatch/tellywatch.db"),
        "docs/ard.md must reference ~/.tellywatch/tellywatch.db"
    );
    assert!(
        ard.contains("~/.tellywatch/tellywatch.toml"),
        "docs/ard.md must reference ~/.tellywatch/tellywatch.toml"
    );

    // Specific path checks for vision.md
    let vision = std::fs::read_to_string(
        workspace_dir
            .join("forge")
            .join("registry")
            .join("vision.md"),
    )
    .unwrap();
    assert!(
        vision.contains("~/.tellywatch/tellywatch.db"),
        "vision.md must reference ~/.tellywatch/tellywatch.db"
    );
}
