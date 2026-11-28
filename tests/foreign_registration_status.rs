#[cfg(unix)]
#[test]
fn foreign_mcp_registration_is_not_reported_as_promptfm_connected() {
    use promptfm::config::{Config, Paths};
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};

    let directory = tempfile::TempDir::new().unwrap();
    let paths = Paths::discover(Some(directory.path().to_path_buf())).unwrap();
    Config::default().save(&paths).unwrap();
    let bin = directory.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let executable = bin.join("codex");
    fs::write(&executable, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let codex = paths.home.join(".codex");
    fs::create_dir_all(&codex).unwrap();
    fs::write(
        codex.join("config.toml"),
        "[mcp_servers.promptfm]\ncommand = \"/foreign/server\"\nargs = [\"serve\"]\n",
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .arg("--state-dir")
        .arg(directory.path())
        .args(["--json", "status"])
        .env("PATH", &bin)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let status: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let codex = status["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|agent| agent["agent"] == "codex")
        .unwrap();
    assert_eq!(
        codex["registered"], false,
        "A foreign MCP server named promptfm must not be reported as a connected PromptFM integration"
    );
}
