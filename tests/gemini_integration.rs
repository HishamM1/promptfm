#![cfg(unix)]

use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use tempfile::TempDir;

fn prepare(dir: &Path) {
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::write(dir.join("bin/gemini"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(dir.join("bin/gemini"), fs::Permissions::from_mode(0o700)).unwrap();
}

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("GEMINI_CLI_HOME", dir.join("gemini-home"))
        .env("PATH", dir.join("bin"))
        .args(args)
        .output()
        .unwrap()
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn gemini_install_uses_its_configured_home_without_granting_trust() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path();
    prepare(dir);
    let home = dir.join("gemini-home/.gemini");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        home.join("settings.json"),
        json!({"theme":"dark", "mcpServers":{"other":{"command":"other"}}}).to_string(),
    )
    .unwrap();
    fs::write(home.join("GEMINI.md"), "Keep existing guidance\n").unwrap();

    let result = run(
        dir,
        &[
            "--json",
            "install",
            "--agent",
            "gemini",
            "--non-interactive",
        ],
    );
    assert!(result.status.success(), "{result:?}");
    let settings = read_json(&home.join("settings.json"));
    assert_eq!(settings["theme"], "dark");
    assert_eq!(settings["mcpServers"]["other"]["command"], "other");
    assert!(
        settings["mcpServers"]["promptfm"]["command"]
            .as_str()
            .is_some_and(|path| Path::new(path).is_absolute())
    );
    assert_ne!(settings["mcpServers"]["promptfm"]["trust"], true);
    let instructions = fs::read_to_string(home.join("GEMINI.md")).unwrap();
    assert!(instructions.contains("Keep existing guidance"));
    assert!(instructions.contains("<!-- PROMPTFM:START -->"));
    assert!(!dir.join("home/.gemini/settings.json").exists());
}

#[test]
fn changing_gemini_context_disconnects_status_but_still_allows_uninstall() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path();
    prepare(dir);
    let root = dir.join("state");
    let root_arg = root.to_str().unwrap();
    let install = run(
        dir,
        &[
            "--state-dir",
            root_arg,
            "--json",
            "install",
            "--agent",
            "gemini",
            "--non-interactive",
        ],
    );
    assert!(install.status.success(), "{install:?}");
    let home = root.join("agents/.gemini");
    let mut settings = read_json(&home.join("settings.json"));
    settings["context"] = json!({"fileName": "OTHER.md"});
    settings["custom"] = json!("preserve");
    fs::write(
        home.join("settings.json"),
        serde_json::to_string(&settings).unwrap(),
    )
    .unwrap();
    let status = run(dir, &["--state-dir", root_arg, "--json", "status"]);
    assert!(status.status.success(), "{status:?}");
    let status: Value = serde_json::from_slice(&status.stdout).unwrap();
    let gemini = status["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["agent"] == "gemini")
        .unwrap();
    assert_eq!(gemini["registered"], false);
    assert_eq!(gemini["instructions_installed"], false);
    let uninstall = run(
        dir,
        &[
            "--state-dir",
            root_arg,
            "--json",
            "uninstall",
            "--agent",
            "gemini",
        ],
    );
    assert!(uninstall.status.success(), "{uninstall:?}");
    let settings = read_json(&home.join("settings.json"));
    assert_eq!(settings["context"]["fileName"], "OTHER.md");
    assert_eq!(settings["custom"], "preserve");
    assert!(settings["mcpServers"].get("promptfm").is_none());
    assert!(
        !fs::read_to_string(home.join("GEMINI.md"))
            .unwrap()
            .contains("<!-- PROMPTFM:START -->")
    );
    assert!(!dir.join("gemini-home/.gemini/settings.json").exists());
}

#[test]
fn incompatible_context_settings_prevent_install_without_changing_user_files() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path();
    prepare(dir);
    let home = dir.join("gemini-home/.gemini");
    fs::create_dir_all(&home).unwrap();
    let original = json!({"context":{"fileName":["OTHER.md"]},"other":"keep"}).to_string();
    fs::write(home.join("settings.json"), &original).unwrap();
    let result = run(
        dir,
        &[
            "--json",
            "install",
            "--agent",
            "gemini",
            "--non-interactive",
        ],
    );
    assert!(!result.status.success());
    assert_eq!(
        fs::read_to_string(home.join("settings.json")).unwrap(),
        original
    );
    assert!(!home.join("GEMINI.md").exists());
}
