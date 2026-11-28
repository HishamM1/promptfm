use std::process::{Command, Stdio};
use tempfile::TempDir;

#[test]
fn mcp_initialization_failure_keeps_stdout_reserved_for_protocol() {
    let dir = TempDir::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .arg("--json")
        .arg("--state-dir")
        .arg(dir.path())
        .arg("mcp")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "An MCP initialization failure must not emit nonprotocol JSON to stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}
