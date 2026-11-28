use promptfm::{
    config::{Config, Paths},
    providers::{MusicProvider, Provider},
};
use std::process::Command;
use tempfile::TempDir;
use url::Url;

#[test]
fn selecting_anghami_uses_the_fixed_public_search_destination() {
    let directory = TempDir::new().unwrap();
    let selection = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args(["--state-dir"])
        .arg(directory.path())
        .args(["config", "--provider", "anghami"])
        .output()
        .unwrap();
    assert!(selection.status.success(), "{selection:?}");

    let paths = Paths::discover(Some(directory.path().to_path_buf())).unwrap();
    assert_eq!(
        Config::load(&paths).unwrap().music.provider,
        Provider::Anghami
    );

    let check = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args(["--state-dir"])
        .arg(directory.path())
        .args(["--json", "test"])
        .output()
        .unwrap();
    assert!(check.status.success(), "{check:?}");
    let result: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    let url = Url::parse(result["sample_search_url"].as_str().unwrap()).unwrap();
    assert_eq!(url.scheme(), "https");
    assert_eq!(url.host_str(), Some("play.anghami.com"));
    assert_eq!(result["provider"], "anghami");
}

#[test]
fn anghami_search_keeps_unicode_and_reserved_characters_inside_one_path_segment() {
    let url = Provider::Anghami
        .build_search_url("../雪 & song?#@evil.example", "Björk/東京", "us")
        .unwrap();
    let segments: Vec<_> = url.path_segments().unwrap().collect();

    assert_eq!(url.scheme(), "https");
    assert_eq!(url.host_str(), Some("play.anghami.com"));
    assert_eq!(url.username(), "");
    assert_eq!(url.password(), None);
    assert_eq!(url.fragment(), None);
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0], "search");
    assert!(segments[1].contains("%2F"));
    assert!(segments[1].contains("%3F"));
    assert!(segments[1].contains("%23"));
    assert!(segments[1].contains("%C3%B6"));
    assert!(segments[1].contains("@evil.example"));
    assert_eq!(url.query(), None);
}
