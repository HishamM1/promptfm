#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn executable(dir: &Path, name: &str, version: &str) {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\nprintf '%s\\n' '{version}'\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn run(root: &TempDir, args: &[&str], isolated: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_promptfm"));
    if isolated {
        command.arg("--state-dir").arg(root.path().join("state"));
    }
    command
        .args(args)
        .env("PATH", root.path().join("bin"))
        .env("HOME", root.path().join("home"))
        .env("XDG_CONFIG_HOME", root.path().join("xdg"))
        .env("XDG_DATA_HOME", root.path().join("data"))
        .env_remove("OPENCODE_CONFIG_DIR")
        .output()
        .unwrap()
}

fn setup(version: &str) -> TempDir {
    let root = TempDir::new().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(root.path().join("home")).unwrap();
    executable(&bin, "claude", "claude 1.0.0");
    executable(&bin, "opencode", version);
    root
}

fn ok(result: &Output) {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn installs_claude_and_opencode_together_and_removes_owned_instructions() {
    let root = setup("2.0.0");
    ok(&run(
        &root,
        &[
            "install",
            "--agent",
            "claude",
            "--agent",
            "opencode",
            "--non-interactive",
        ],
        true,
    ));
    let home = root.path().join("state/agents");
    let file = home.join(".config/opencode/opencode.json");
    let data: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(data["mcp"]["servers"]["promptfm"]["type"], "local");
    assert_eq!(data["mcp"]["servers"]["promptfm"]["command"][3], "mcp");
    let instructions = home.join(".config/opencode/AGENTS.md");
    assert!(
        fs::read_to_string(&instructions)
            .unwrap()
            .contains("PROMPTFM:START")
    );
    ok(&run(&root, &["uninstall", "--agent", "opencode"], true));
    assert!(
        !instructions.exists(),
        "A PromptFM-created file must not shadow later Claude instructions"
    );
    assert!(home.join(".claude/CLAUDE.md").exists());
    let after: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    assert!(after["mcp"]["servers"].get("promptfm").is_none());
}

#[test]
fn uninstall_preserves_instructions_added_after_installation() {
    let root = setup("2.0.0");
    ok(&run(
        &root,
        &["install", "--agent", "opencode", "--non-interactive"],
        true,
    ));
    let instructions = root.path().join("state/agents/.config/opencode/AGENTS.md");
    let original = fs::read_to_string(&instructions).unwrap();
    fs::write(
        &instructions,
        format!("{original}\nKeep these personal instructions.\n"),
    )
    .unwrap();
    ok(&run(&root, &["uninstall", "--agent", "opencode"], true));
    let after = fs::read_to_string(instructions).unwrap();
    assert!(after.contains("Keep these personal instructions."));
    assert!(!after.contains("PROMPTFM:START"));
}

#[test]
fn refuses_jsonc_without_touching_existing_configuration() {
    let root = setup("2.0.0");
    let folder = root.path().join("state/agents/.config/opencode");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("opencode.jsonc");
    let existing = "{\n  // keep this comment\n  \"theme\": \"dark\"\n}\n";
    fs::write(&file, existing).unwrap();
    let result = run(
        &root,
        &["install", "--agent", "opencode", "--non-interactive"],
        true,
    );
    assert!(!result.status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), existing);
    assert!(!folder.join("AGENTS.md").exists());
}

#[test]
fn rejects_unverified_major_version_before_writing_agent_files() {
    let root = setup("1.2.3");
    let result = run(
        &root,
        &["install", "--agent", "opencode", "--non-interactive"],
        true,
    );
    assert!(!result.status.success());
    assert!(
        !root
            .path()
            .join("state/agents/.config/opencode/opencode.json")
            .exists()
    );
    assert!(
        !root
            .path()
            .join("state/agents/.config/opencode/AGENTS.md")
            .exists()
    );
}

#[test]
fn installs_into_xdg_configuration_directory_when_not_isolated() {
    let root = setup("2.0.0");
    ok(&run(
        &root,
        &["install", "--agent", "opencode", "--non-interactive"],
        false,
    ));
    assert!(root.path().join("xdg/opencode/opencode.json").exists());
    assert!(root.path().join("xdg/opencode/AGENTS.md").exists());
    assert!(
        !root
            .path()
            .join("home/.config/opencode/opencode.json")
            .exists()
    );
    ok(&run(&root, &["uninstall", "--agent", "opencode"], false));
    assert!(!root.path().join("xdg/opencode/AGENTS.md").exists());
}
