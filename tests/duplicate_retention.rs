use anyhow::Result;
use promptfm::{
    config::{Config, Paths},
    playback::{PlaybackDetector, PlaybackStatus, UrlOpener},
    recommendation::{Clock, RecommendationInput, RecommendationService},
};
use std::sync::atomic::{AtomicI64, Ordering};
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
        panic!("Suggest-only recommendations must not open music")
    }
}

#[test]
fn duplicate_window_survives_shorter_history_retention() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let mut config = Config::default();
    config.recommendations.retention_days = 1;
    config.recommendations.duplicate_window_days = 7;
    if let Err(error) = config.save(&paths) {
        let message = error.to_string().to_lowercase();
        assert!(message.contains("retention") && message.contains("duplicate"));
        return;
    }
    let environment = Environment(AtomicI64::new(1_700_000_000));
    let service = RecommendationService {
        paths: &paths,
        detector: &environment,
        opener: &environment,
        clock: &environment,
    };
    let input = RecommendationInput {
        song: "Blue Monday".into(),
        artist: "New Order".into(),
        mood: "focused".into(),
        reason: "A coding milestone".into(),
        album: None,
        session_id: None,
    };
    assert_eq!(service.recommend(input.clone()).unwrap().status, "accepted");
    environment.0.fetch_add(2 * 86400, Ordering::SeqCst);
    assert_eq!(
        service
            .recommend(input)
            .unwrap()
            .rejection_reason
            .as_deref(),
        Some("duplicate_recommendation"),
        "History expiry must not silently shorten the configured duplicate window"
    );
}
