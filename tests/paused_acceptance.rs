use anyhow::Result;
use promptfm::{
    config::{Config, Paths},
    playback::{PlaybackDetector, PlaybackStatus, UrlOpener},
    recommendation::{Clock, RecommendationInput, RecommendationService},
    storage,
};
use rusqlite::TransactionBehavior;
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};
use tempfile::TempDir;
use url::Url;

#[test]
fn pausing_while_a_recommendation_waits_for_history_rejects_without_persistence() {
    struct NotifyingClock(mpsc::Sender<()>);
    impl Clock for NotifyingClock {
        fn now(&self) -> i64 {
            let _ = self.0.send(());
            1_700_000_000
        }
    }
    struct Detector;
    impl PlaybackDetector for Detector {
        fn detect(&self) -> Result<PlaybackStatus> {
            Ok(PlaybackStatus::Unknown)
        }
    }
    struct Opener;
    impl UrlOpener for Opener {
        fn open(&self, _: &Url) -> Result<()> {
            panic!("A paused recommendation must never open a URL")
        }
    }

    let directory = TempDir::new().unwrap();
    let paths = Arc::new(Paths::discover(Some(directory.path().to_path_buf())).unwrap());
    Config::default().save(&paths).unwrap();
    let mut database = storage::connect(&paths).unwrap();
    let transaction = database
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let (snapshot_sent, snapshot_ready) = mpsc::channel();
    let worker_paths = Arc::clone(&paths);
    let worker = std::thread::spawn(move || {
        let clock = NotifyingClock(snapshot_sent);
        RecommendationService {
            paths: &worker_paths,
            detector: &Detector,
            opener: &Opener,
            clock: &clock,
        }
        .recommend(RecommendationInput {
            song: "Don't Stop Me Now".into(),
            artist: "Queen".into(),
            mood: "triumphant".into(),
            reason: "The tests passed".into(),
            album: None,
            session_id: None,
        })
        .unwrap()
    });
    assert!(matches!(
        snapshot_ready.recv_timeout(Duration::from_secs(1)),
        Ok(()) | Err(mpsc::RecvTimeoutError::Timeout)
    ));
    let mut paused = Config::load(&paths).unwrap();
    paused.enabled = false;
    paused.save(&paths).unwrap();
    transaction.commit().unwrap();
    let result = worker.join().unwrap();
    assert_eq!(
        result.rejection_reason.as_deref(),
        Some("paused"),
        "Pausing before history becomes writable must reject the pending recommendation"
    );
    assert!(storage::list(&database, 10).unwrap().is_empty());
}
