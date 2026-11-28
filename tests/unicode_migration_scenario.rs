use promptfm::config::{Config, Paths};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};
use tempfile::TempDir;

#[test]
fn migrated_unicode_song_still_blocks_an_equivalent_recommendation_after_history_expires() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let mut config = Config::default();
    config.recommendations.retention_days = 1;
    config.recommendations.duplicate_window_days = 7;
    config.save(&paths).unwrap();
    fs::create_dir_all(&paths.data_dir).unwrap();
    let db = Connection::open(paths.database()).unwrap();
    db.execute_batch("CREATE TABLE history (id INTEGER PRIMARY KEY AUTOINCREMENT, song TEXT NOT NULL, artist TEXT NOT NULL, album TEXT, provider TEXT NOT NULL, url TEXT NOT NULL, mood TEXT NOT NULL, reason TEXT, timestamp INTEGER NOT NULL, action TEXT NOT NULL, session_id TEXT, feedback TEXT, normalized_song TEXT NOT NULL, normalized_artist TEXT NOT NULL); CREATE TABLE state (key TEXT PRIMARY KEY, value INTEGER NOT NULL); CREATE INDEX history_time ON history(timestamp); PRAGMA user_version=2;").unwrap();
    let song = "Jo\u{301}ga";
    let artist = "Bjo\u{308}rk";
    db.execute("INSERT INTO history(song,artist,provider,url,mood,timestamp,action,normalized_song,normalized_artist) VALUES (?1,?2,'\"spotify\"','https://open.spotify.com/search/test','calm',?3,'suggested',?4,?5)", rusqlite::params![song, artist, chrono::Utc::now().timestamp() - 2 * 86400, song.to_lowercase(), artist.to_lowercase()]).unwrap();
    drop(db);
    let history = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args([
            "--state-dir",
            dir.path().to_str().unwrap(),
            "--json",
            "history",
        ])
        .output()
        .unwrap();
    assert!(
        history.status.success(),
        "{}",
        String::from_utf8_lossy(&history.stderr)
    );
    let visible: Value = serde_json::from_slice(&history.stdout).unwrap();
    assert_eq!(visible.as_array().unwrap().len(), 0);
    let mut child = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args(["--state-dir", dir.path().to_str().unwrap(), "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut send = |value: Value| {
        serde_json::to_writer(&mut stdin, &value).unwrap();
        writeln!(stdin).unwrap();
        stdin.flush().unwrap();
    };
    send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"unicode-migration-test","version":"1"}}}),
    );
    let mut line = String::new();
    assert!(stdout.read_line(&mut line).unwrap() > 0);
    send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    send(
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"recommend_song","arguments":{"song":"Jóga","artist":"Björk","mood":"calm","reason":"A milestone"}}}),
    );
    line.clear();
    assert!(stdout.read_line(&mut line).unwrap() > 0);
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(
        response["result"]["structuredContent"]["rejection_reason"],
        "duplicate_recommendation"
    );
    child.kill().unwrap();
    child.wait().unwrap();
}
