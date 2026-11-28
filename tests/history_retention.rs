use promptfm::{
    config::{Config, Paths},
    storage,
};
use serde_json::Value;
use std::process::Command;
use tempfile::TempDir;

#[test]
fn history_reads_expire_old_recommendations_while_paused() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let mut config = Config {
        enabled: false,
        ..Config::default()
    };
    config.recommendations.retention_days = 1;
    config.save(&paths).unwrap();
    let connection = storage::connect(&paths).unwrap();
    connection.execute(
        "INSERT INTO history(song,artist,provider,url,mood,timestamp,action,normalized_song,normalized_artist) VALUES ('Expired Song','Artist','\"spotify\"','https://open.spotify.com/search/Expired','calm',?1,'suggested','expired song','artist')",
        [chrono::Utc::now().timestamp() - 2 * 86400],
    ).unwrap();
    drop(connection);

    let output = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .arg("--state-dir")
        .arg(dir.path())
        .args(["--json", "history"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let history: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        history,
        serde_json::json!([]),
        "History reads must honor retention even when no new recommendations are accepted"
    );
}
