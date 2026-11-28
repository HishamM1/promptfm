use promptfm::{
    agents::{Adapter, Agent, AgentAdapter},
    config::Paths,
};
use std::{fs, path::Path};
use tempfile::TempDir;

#[test]
fn installed_mcp_registration_preserves_selected_state_directory() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    Adapter {
        agent: Agent::Claude,
        paths: &paths,
        executable: Path::new("/opt/promptfm"),
    }
    .install(false)
    .unwrap();
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(paths.home.join(".claude.json")).unwrap())
            .unwrap();
    assert_eq!(
        config["mcpServers"]["promptfm"]["args"],
        serde_json::json!(["--state-dir", dir.path(), "mcp"]),
        "The installed MCP server must use the explicitly selected state directory"
    );
}
