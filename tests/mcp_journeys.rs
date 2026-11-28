use promptfm::{
    config::{Config, OpeningPolicy, Paths},
    providers::{MusicProvider, Provider},
    storage,
};
use serde_json::{Value, json};
use std::{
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
            .arg("--state-dir")
            .arg(dir.path())
            .arg("mcp")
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
        let response = client.request(
            "initialize",
            json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "promptfm-integration-tests", "version": "1"}
            }),
        );
        assert_eq!(response["result"]["protocolVersion"], "2025-03-26");
        client.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        client
    }

    fn send(&mut self, value: Value) {
        serde_json::to_writer(&mut self.stdin, &value).unwrap();
        writeln!(self.stdin).unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}));
        let mut line = String::new();
        assert!(
            self.stdout.read_line(&mut line).unwrap() > 0,
            "MCP server exited"
        );
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["id"], self.id);
        response
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name": name, "arguments": arguments}))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn input(song: &str) -> Value {
    json!({"song": song, "artist": "Björk", "mood": "hopeful", "reason": "private project detail"})
}

#[test]
fn agent_recommendation_is_saved_without_private_reason_and_cooldown_blocks_a_second_song() {
    let dir = TempDir::new().unwrap();
    let mut client = Client::start(&dir);
    let tools = client.request("tools/list", json!({}));
    let names: Vec<_> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for name in [
        "recommend_song",
        "get_preferences",
        "get_recent_recommendations",
        "get_recommendation_status",
        "open_recommendation",
    ] {
        assert!(names.contains(&name));
    }
    let first = client.tool("recommend_song", input("Jóga & Joy"));
    let result = &first["result"]["structuredContent"];
    assert_eq!(result["status"], "accepted");
    assert_eq!(result["action"], "suggested");
    assert_eq!(result["link_type"], "search");
    let url = url::Url::parse(result["url"].as_str().unwrap()).unwrap();
    assert_eq!(url.host_str(), Some("open.spotify.com"));
    assert!(url.path().contains("%C3%B3"));
    let second = client.tool("recommend_song", input("Another song"));
    assert_eq!(
        second["result"]["structuredContent"]["rejection_reason"],
        "cooldown_active"
    );
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let history = storage::list(&storage::connect(&paths).unwrap(), 10).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].song, "Jóga & Joy");
    assert_eq!(history[0].reason, None);
}

#[test]
fn agent_cannot_open_an_ask_mode_recommendation_by_claiming_consent() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let mut config = Config::default();
    config.playback.policy = OpeningPolicy::AskBeforeOpening;
    config.save(&paths).unwrap();
    let mut client = Client::start(&dir);
    let accepted = client.tool("recommend_song", input("Song"));
    let result = &accepted["result"]["structuredContent"];
    assert_eq!(result["action"], "confirmation_required");
    let id = result["id"].as_i64().unwrap();
    let denied = client.tool("open_recommendation", json!({"id": id}));
    assert_eq!(
        denied["result"]["structuredContent"]["rejection_reason"],
        "user_authorization_required"
    );
    let forged = client.tool(
        "open_recommendation",
        json!({"id": id, "user_consented": true, "url": "https://attacker.invalid"}),
    );
    assert!(forged.get("error").is_some() || forged["result"]["isError"] == true);
    let history = storage::list(&storage::connect(&paths).unwrap(), 10).unwrap();
    assert_eq!(history[0].action, "confirmation_required");
}

#[test]
fn agent_respects_quiet_hours_and_pause_without_storing_recommendations() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let mut config = Config::default();
    config.quiet_hours.enabled = true;
    config.quiet_hours.start = "00:00".into();
    config.quiet_hours.end = "00:00".into();
    config.save(&paths).unwrap();
    let mut client = Client::start(&dir);
    let blocked = client.tool("recommend_song", input("Song"));
    assert_eq!(
        blocked["result"]["structuredContent"]["rejection_reason"],
        "quiet_hours"
    );
    config.quiet_hours.enabled = false;
    config.enabled = false;
    config.save(&paths).unwrap();
    let paused = client.tool("recommend_song", input("Song"));
    assert_eq!(
        paused["result"]["structuredContent"]["rejection_reason"],
        "paused"
    );
    assert!(
        storage::list(&storage::connect(&paths).unwrap(), 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn control_characters_and_unexpected_tool_fields_are_rejected_without_history() {
    let dir = TempDir::new().unwrap();
    let mut client = Client::start(&dir);
    let bad = client.tool("recommend_song", input("Song\u{1b}[31m"));
    assert_eq!(
        bad["result"]["structuredContent"]["rejection_reason"],
        "invalid_input"
    );
    let mut extra = input("Song");
    extra["url"] = json!("https://attacker.invalid");
    let forged = client.tool("recommend_song", extra);
    assert!(forged.get("error").is_some() || forged["result"]["isError"] == true);
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    assert!(
        storage::list(&storage::connect(&paths).unwrap(), 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn provider_searches_encode_unicode_and_url_injection_without_changing_destination() {
    let song = "../雪 & song?#@evil.example";
    let artist = "Björk/東京";
    for (provider, host) in [
        (Provider::Spotify, "open.spotify.com"),
        (Provider::YoutubeMusic, "music.youtube.com"),
        (Provider::AppleMusic, "music.apple.com"),
        (Provider::Deezer, "www.deezer.com"),
        (Provider::Tidal, "listen.tidal.com"),
        (Provider::Youtube, "www.youtube.com"),
    ] {
        let url = provider.build_search_url(song, artist, "us").unwrap();
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some(host));
        assert_eq!(url.fragment(), None);
        assert_eq!(url.username(), "");
        if let Some((_, query)) = url.query_pairs().next() {
            assert_eq!(query, format!("{song} {artist}"));
            assert_eq!(url.query_pairs().count(), 1);
        } else {
            let segments: Vec<_> = url.path_segments().unwrap().collect();
            assert_eq!(segments.len(), 2);
            assert_eq!(segments[0], "search");
            assert!(segments[1].contains("%2F"));
        }
    }
    assert!(
        Provider::AppleMusic
            .build_search_url(song, artist, "../evil")
            .is_err()
    );
}
