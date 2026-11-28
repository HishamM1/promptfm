use anyhow::Result;
use promptfm::{
    config::Paths,
    playback::{PlaybackDetector, PlaybackStatus, UrlOpener},
    recommendation::{Clock, RecommendationInput, RecommendationService},
};
use std::sync::atomic::{AtomicI64, Ordering};
use tempfile::TempDir;
use url::Url;

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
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
        panic!("Suggest-only recommendations must not open a URL")
    }
}

#[test]
fn canonically_equivalent_unicode_recommendations_are_duplicates() {
    let dir = TempDir::new().unwrap();
    let paths = Paths::discover(Some(dir.path().to_path_buf())).unwrap();
    let clock = TestClock(AtomicI64::new(1_700_000_000));
    let service = RecommendationService {
        paths: &paths,
        detector: &Detector,
        opener: &Opener,
        clock: &clock,
    };
    let mut input = RecommendationInput {
        song: "Jóga".into(),
        artist: "Björk".into(),
        mood: "focused".into(),
        reason: "A fitting atmosphere for this milestone".into(),
        album: None,
        session_id: None,
    };
    assert_eq!(service.recommend(input.clone()).unwrap().status, "accepted");
    clock.0.fetch_add(1201, Ordering::SeqCst);
    input.song = "Jo\u{301}ga".into();
    input.artist = "Bjo\u{308}rk".into();
    assert_eq!(
        service
            .recommend(input)
            .unwrap()
            .rejection_reason
            .as_deref(),
        Some("duplicate_recommendation"),
        "Canonically equivalent Unicode song and artist names must identify the same recommendation"
    );
}
