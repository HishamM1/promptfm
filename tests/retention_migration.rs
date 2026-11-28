use promptfm::config::{Config, Paths};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};
use tempfile::TempDir;

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    id: u64,
}

impl Client {
    fn start(dir: &TempDir) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_promptfm"))
            .args(["--state-dir", dir.path().to_str().unwrap(), "mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut client = Self {
            child,
            stdin,
            stdout,
            id: 0,
        };
        client.request("initialize", json!({"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"retention-test","version":"1"}}));
        client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        client
    }

    fn send(&mut self, value: Value) {
        serde_json::to_writer(&mut self.stdin, &value).unwrap();
        writeln!(self.stdin).unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}));
        let mut line = String::new();
        assert!(self.stdout.read_line(&mut line).unwrap() > 0);
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["id"], self.id);
        response
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":arguments}))["result"]["structuredContent"].clone()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn legacy_database(paths: &Paths, timestamp: i64) {
    fs::create_dir_all(&paths.data_dir).unwrap();
    let db = Connection::open(paths.database()).unwrap();
    db.execute_batch("CREATE TABLE history (id INTEGER PRIMARY KEY, song TEXT NOT NULL, artist TEXT NOT NULL, album TEXT, provider TEXT NOT NULL, url TEXT NOT NULL, mood TEXT NOT NULL, reason TEXT, timestamp INTEGER NOT NULL, action TEXT NOT NULL, session_id TEXT, feedback TEXT, normalized_song TEXT NOT NULL, normalized_artist TEXT NOT NULL); CREATE TABLE state (key TEXT PRIMARY KEY, value INTEGER NOT NULL); CREATE INDEX history_time ON history(timestamp); PRAGMA user_version=1;").unwrap();
    db.execute("INSERT INTO history(id,song,artist,provider,url,mood,timestamp,action,normalized_song,normalized_artist) VALUES (41,'Old Song','Artist','\"spotify\"','https://open.spotify.com/search/Old','calm',?1,'suggested','old song','artist')", [timestamp]).unwrap();
    db.execute(
        "INSERT INTO state(key,value) VALUES ('last_recommendation',?1)",
        [timestamp],
    )
    .unwrap();
}

#[test]
fn migration_preserves_history_and_cooldown_and_never_reuses_cleared_ids() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let now = chrono::Utc::now().timestamp();
    legacy_database(&paths, now - 30);
    let output = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args([
            "--state-dir",
            dir.path().to_str().unwrap(),
            "--json",
            "history",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let history: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(history[0]["id"], 41);
    assert_eq!(history[0]["song"], "Old Song");
    let clear = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args([
            "--state-dir",
            dir.path().to_str().unwrap(),
            "history",
            "--clear",
            "--yes",
        ])
        .output()
        .unwrap();
    assert!(clear.status.success());
    let mut client = Client::start(&dir);
    let input = json!({"song":"New Song","artist":"Artist","mood":"joyful","reason":"A milestone"});
    let blocked = client.tool("recommend_song", input.clone());
    assert_eq!(blocked["rejection_reason"], "cooldown_active");
    let db = Connection::open(paths.database()).unwrap();
    db.execute(
        "UPDATE state SET value=?1 WHERE key='last_recommendation'",
        [now - 7200],
    )
    .unwrap();
    drop(db);
    let accepted = client.tool("recommend_song", input);
    assert_eq!(accepted["status"], "accepted");
    assert!(accepted["id"].as_i64().unwrap() > 41);
}

#[test]
fn agent_recent_history_omits_expired_songs_and_keeps_recent_ones() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let mut config = Config::default();
    config.recommendations.retention_days = 1;
    config.save(&paths).unwrap();
    let now = chrono::Utc::now().timestamp();
    legacy_database(&paths, now - 2 * 86400);
    let db = Connection::open(paths.database()).unwrap();
    db.execute("INSERT INTO history(id,song,artist,provider,url,mood,timestamp,action,normalized_song,normalized_artist) VALUES (42,'Recent Song','Artist','\"spotify\"','https://open.spotify.com/search/Recent','calm',?1,'suggested','recent song','artist')", params![now]).unwrap();
    drop(db);
    let mut client = Client::start(&dir);
    let response = client.request(
        "tools/call",
        json!({"name":"get_recent_recommendations","arguments":{}}),
    );
    let recent: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        recent
            .as_array()
            .unwrap_or_else(|| panic!("unexpected response: {recent}"))
            .len(),
        1
    );
    assert_eq!(recent[0]["song"], "Recent Song");
    let db = Connection::open(paths.database()).unwrap();
    let count: i64 = db
        .query_row("SELECT COUNT(*) FROM history WHERE id=41", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 0);
}
