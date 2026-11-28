use anyhow::Result;
use promptfm::{
    config::{Config, Paths},
    playback::{PlaybackDetector, PlaybackStatus, UrlOpener},
    recommendation::{Clock, RecommendationInput, RecommendationService},
};
use rusqlite::Connection;
use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicI64, Ordering},
};
use tempfile::TempDir;
use url::Url;

struct Environment(AtomicI64);

impl Clock for Environment {
    fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}
impl PlaybackDetector for Environment {
    fn detect(&self) -> Result<PlaybackStatus> {
        Ok(PlaybackStatus::Unknown)
    }
}
impl UrlOpener for Environment {
    fn open(&self, _: &Url) -> Result<()> {
        panic!("Suggest-only mode must not open music")
    }
}

fn input() -> RecommendationInput {
    RecommendationInput {
        song: "Blue Monday".into(),
        artist: "New Order".into(),
        mood: "focused".into(),
        reason: "A milestone".into(),
        album: None,
        session_id: None,
    }
}

fn legacy_v2(paths: &Paths, timestamp: i64) {
    fs::create_dir_all(&paths.data_dir).unwrap();
    let db = Connection::open(paths.database()).unwrap();
    db.execute_batch("CREATE TABLE history (id INTEGER PRIMARY KEY AUTOINCREMENT, song TEXT NOT NULL, artist TEXT NOT NULL, album TEXT, provider TEXT NOT NULL, url TEXT NOT NULL, mood TEXT NOT NULL, reason TEXT, timestamp INTEGER NOT NULL, action TEXT NOT NULL, session_id TEXT, feedback TEXT, normalized_song TEXT NOT NULL, normalized_artist TEXT NOT NULL); CREATE TABLE state (key TEXT PRIMARY KEY, value INTEGER NOT NULL); CREATE INDEX history_time ON history(timestamp); PRAGMA user_version=2;").unwrap();
    db.execute("INSERT INTO history(song,artist,provider,url,mood,timestamp,action,normalized_song,normalized_artist) VALUES ('Blue Monday','New Order','\"spotify\"','https://open.spotify.com/search/Blue','focused',?1,'suggested','blue monday','new order')", [timestamp]).unwrap();
}

fn configured(dir: &TempDir, retention: u32, window: u32) -> Paths {
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let mut config = Config::default();
    config.recommendations.retention_days = retention;
    config.recommendations.duplicate_window_days = window;
    config.save(&paths).unwrap();
    paths
}

#[test]
fn upgraded_history_blocks_a_duplicate_even_after_the_original_entry_expires() {
    let dir = TempDir::new().unwrap();
    let paths = configured(&dir, 1, 7);
    let now = chrono::Utc::now().timestamp();
    legacy_v2(&paths, now - 2 * 86400);
    let environment = Environment(AtomicI64::new(now));
    let service = RecommendationService {
        paths: &paths,
        detector: &environment,
        opener: &environment,
        clock: &environment,
    };
    let result = service.recommend(input()).unwrap();
    assert_eq!(
        result.rejection_reason.as_deref(),
        Some("duplicate_recommendation")
    );
    let db = Connection::open(paths.database()).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM history", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn increasing_the_window_still_blocks_songs_in_retained_history() {
    let dir = TempDir::new().unwrap();
    let paths = configured(&dir, 90, 1);
    let now = chrono::Utc::now().timestamp();
    let environment = Environment(AtomicI64::new(now));
    let service = RecommendationService {
        paths: &paths,
        detector: &environment,
        opener: &environment,
        clock: &environment,
    };
    assert_eq!(service.recommend(input()).unwrap().status, "accepted");
    environment.0.store(now + 2 * 86400, Ordering::SeqCst);
    service.status().unwrap();
    let mut config = Config::load(&paths).unwrap();
    config.recommendations.duplicate_window_days = 7;
    config.save(&paths).unwrap();
    assert_eq!(
        service
            .recommend(input())
            .unwrap()
            .rejection_reason
            .as_deref(),
        Some("duplicate_recommendation")
    );
}

#[test]
fn clearing_history_forgets_duplicates_but_keeps_the_cooldown() {
    let dir = TempDir::new().unwrap();
    let paths = configured(&dir, 1, 7);
    let now = chrono::Utc::now().timestamp();
    let environment = Environment(AtomicI64::new(now));
    let service = RecommendationService {
        paths: &paths,
        detector: &environment,
        opener: &environment,
        clock: &environment,
    };
    assert_eq!(service.recommend(input()).unwrap().status, "accepted");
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
    assert!(
        clear.status.success(),
        "{}",
        String::from_utf8_lossy(&clear.stderr)
    );
    assert_eq!(
        service
            .recommend(input())
            .unwrap()
            .rejection_reason
            .as_deref(),
        Some("cooldown_active")
    );
    environment.0.store(now + 3600, Ordering::SeqCst);
    assert_eq!(service.recommend(input()).unwrap().status, "accepted");
}
