use promptfm::{config::Paths, providers::Provider, storage};
use rusqlite::{Connection, params};
use std::{
    fs,
    process::{Command, Output},
};
use tempfile::TempDir;

const DAY: i64 = 24 * 60 * 60;

fn paths(directory: &TempDir) -> Paths {
    Paths::discover(Some(directory.path().to_path_buf())).unwrap()
}

fn add_history(
    connection: &Connection,
    song: &str,
    artist: &str,
    mood: &str,
    reason: &str,
    timestamp: i64,
    session_id: Option<&str>,
) {
    let provider = serde_json::to_string(&Provider::Spotify).unwrap();
    connection
        .execute(
            "INSERT INTO history(song,artist,album,provider,url,mood,reason,timestamp,action,session_id,feedback,normalized_song,normalized_artist) VALUES (?1,?2,NULL,?3,'https://open.spotify.com/search/',?4,?5,?6,'suggested',?7,NULL,?8,?9)",
            params![
                song,
                artist,
                provider,
                mood,
                reason,
                timestamp,
                session_id,
                song.to_lowercase(),
                artist.to_lowercase()
            ],
        )
        .unwrap();
}

fn run_wrapped(directory: &TempDir, output: &std::path::Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args(["--state-dir"])
        .arg(directory.path())
        .args(["--json", "wrapped", "--output"])
        .arg(output)
        .output()
        .unwrap()
}

fn report(output: &Output) -> serde_json::Value {
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn wrapped_reports_an_empty_window_without_creating_a_card() {
    let directory = TempDir::new().unwrap();
    let paths = paths(&directory);
    let now = chrono::Utc::now().timestamp();
    let connection = storage::connect(&paths).unwrap();
    add_history(
        &connection,
        "Older track",
        "Older artist",
        "old mood",
        "old private reason",
        now - 7 * DAY - 60,
        Some("old session id"),
    );
    add_history(
        &connection,
        "Future track",
        "Future artist",
        "future mood",
        "future private reason",
        now + 60,
        Some("future session id"),
    );
    let output_path = directory.path().join("empty.svg");

    let output = run_wrapped(&directory, &output_path);
    let value = report(&output);

    assert_eq!(value["status"], "empty");
    assert_eq!(value["recommendations"], 0);
    assert_eq!(value["standout_track"], serde_json::Value::Null);
    assert!(!output_path.exists());
}

#[test]
fn wrapped_card_summarizes_recent_local_recommendations_without_private_metadata() {
    let directory = TempDir::new().unwrap();
    let paths = paths(&directory);
    let now = chrono::Utc::now().timestamp();
    let connection = storage::connect(&paths).unwrap();
    add_history(
        &connection,
        "Nightcall",
        "Kavinsky",
        "debugging",
        "private project reason",
        now - 4,
        Some("session-secret-a"),
    );
    add_history(
        &connection,
        "The Girl from Ipanema",
        "Stan Getz",
        "deep focus",
        "private database detail",
        now - 10,
        Some("session-secret-b"),
    );
    add_history(
        &connection,
        "nightcall",
        "KAVINSKY",
        "deep focus",
        "another private detail",
        now - 12,
        Some("session-secret-a"),
    );
    add_history(
        &connection,
        "</text><script>alert(1)</script>&",
        "Artist \"X\"",
        "debugging",
        "secret-project-name",
        now - 2,
        Some("session-secret-c"),
    );
    add_history(
        &connection,
        "Outside the recap",
        "Old artist",
        "old mood",
        "old private reason",
        now - 7 * DAY - 60,
        Some("old session id"),
    );
    let output_path = directory.path().join("weekly.svg");

    let output = run_wrapped(&directory, &output_path);
    let value = report(&output);
    let svg = fs::read_to_string(&output_path).unwrap();

    assert_eq!(value["status"], "created");
    assert_eq!(value["recommendations"], 4);
    assert_eq!(value["unique_tracks"], 3);
    assert_eq!(value["tagged_sessions"], 3);
    assert_eq!(value["dominant_mood"], "debugging");
    assert_eq!(value["top_artist"], "Kavinsky");
    assert_eq!(
        value["standout_track"]["song"],
        "</text><script>alert(1)</script>&"
    );
    assert_eq!(value["output"], output_path.to_str().unwrap());
    assert!(svg.starts_with("<svg "));
    assert!(svg.contains("width=\"1200\" height=\"1200\""));
    assert!(svg.contains("&lt;/text&gt;&lt;script&gt;alert(1)&lt;/script&gt;&amp;"));
    assert!(svg.contains("Artist &quot;X&quot;"));
    assert!(!svg.contains("</text><script>"));
    assert!(!svg.contains("private project reason"));
    assert!(!svg.contains("private database detail"));
    assert!(!svg.contains("another private detail"));
    assert!(!svg.contains("secret-project-name"));
    assert!(!svg.contains("session-secret"));
    assert!(!svg.contains("open.spotify.com"));
}

#[test]
fn wrapped_includes_the_full_window_instead_of_the_history_list_limit() {
    let directory = TempDir::new().unwrap();
    let paths = paths(&directory);
    let now = chrono::Utc::now().timestamp();
    let mut connection = storage::connect(&paths).unwrap();
    let transaction = connection.transaction().unwrap();
    for index in 0..1005 {
        add_history(
            &transaction,
            "One repeated track",
            "One artist",
            "steady focus",
            "private reason",
            now - i64::from(index),
            None,
        );
    }
    transaction.commit().unwrap();
    let output_path = directory.path().join("full-window.svg");

    let value = report(&run_wrapped(&directory, &output_path));

    assert_eq!(value["recommendations"], 1005);
    assert_eq!(value["unique_tracks"], 1);
    assert_eq!(value["tagged_sessions"], 0);
}

#[test]
fn wrapped_refuses_to_replace_an_existing_card() {
    let directory = TempDir::new().unwrap();
    let paths = paths(&directory);
    let now = chrono::Utc::now().timestamp();
    let connection = storage::connect(&paths).unwrap();
    add_history(
        &connection,
        "A recent track",
        "An artist",
        "steady focus",
        "private reason",
        now - 5,
        None,
    );
    let output_path = directory.path().join("already-exists.svg");
    fs::write(&output_path, "existing user file").unwrap();

    let output = run_wrapped(&directory, &output_path);

    assert!(!output.status.success());
    let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["status"], "error");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("never replaces an existing file")
    );
    assert_eq!(
        fs::read_to_string(output_path).unwrap(),
        "existing user file"
    );
}
