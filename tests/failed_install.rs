#[cfg(unix)]
#[test]
fn failed_install_preserves_agent_files_when_promptfm_config_cannot_be_saved() {
    use promptfm::config::{Config, Paths};
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};

    let directory = tempfile::TempDir::new().unwrap();
    let paths = Paths::discover(Some(directory.path().to_path_buf())).unwrap();
    Config::default().save(&paths).unwrap();
    let target = paths.config_dir.join("original.toml");
    fs::rename(paths.config_file(), &target).unwrap();
    std::os::unix::fs::symlink(&target, paths.config_file()).unwrap();
    let binary_dir = directory.path().join("bin");
    fs::create_dir_all(&binary_dir).unwrap();
    let claude = binary_dir.join("claude");
    fs::write(&claude, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir_all(paths.home.join(".claude")).unwrap();
    let agent_config = paths.home.join(".claude.json");
    let instructions = paths.home.join(".claude/CLAUDE.md");
    let original_config = "{\"unrelated\": true}\n";
    let original_instructions = "Keep these instructions.\n";
    fs::write(&agent_config, original_config).unwrap();
    fs::write(&instructions, original_instructions).unwrap();

    let result = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .arg("--state-dir")
        .arg(directory.path())
        .args([
            "--json",
            "install",
            "--agent",
            "claude",
            "--non-interactive",
        ])
        .env("PATH", &binary_dir)
        .output()
        .unwrap();

    assert!(
        !result.status.success(),
        "Installation must report the save failure"
    );
    assert_eq!(
        (
            fs::read_to_string(&agent_config).unwrap(),
            fs::read_to_string(&instructions).unwrap()
        ),
        (original_config.to_owned(), original_instructions.to_owned()),
        "A failed installation must leave existing agent configuration and instructions untouched"
    );
}
