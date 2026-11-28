use anyhow::{Result, bail};
use promptfm::{
    agents::{Adapter, Agent, AgentAdapter},
    config::{Config, OpeningPolicy, Paths},
    playback::{PlaybackDetector, PlaybackStatus, UrlOpener},
    recommendation::{Clock, RecommendationInput, RecommendationService},
    storage,
};
use std::{
    fs,
    path::Path,
    sync::{
        Arc, Barrier,
        atomic::{AtomicI64, AtomicUsize, Ordering},
    },
};
use tempfile::TempDir;
use url::Url;

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}
struct Detector(PlaybackStatus);
impl PlaybackDetector for Detector {
    fn detect(&self) -> Result<PlaybackStatus> {
        Ok(self.0)
    }
}
struct BrokenDetector;
impl PlaybackDetector for BrokenDetector {
    fn detect(&self) -> Result<PlaybackStatus> {
        bail!("unavailable")
    }
}
#[derive(Default)]
struct Opener(AtomicUsize);
impl UrlOpener for Opener {
    fn open(&self, _: &Url) -> Result<()> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
fn paths(dir: &TempDir) -> Paths {
    Paths::discover(Some(dir.path().to_path_buf())).unwrap()
}
fn input(song: &str, artist: &str) -> RecommendationInput {
    RecommendationInput {
        song: song.into(),
        artist: artist.into(),
        mood: "happy".into(),
        reason: "private project detail".into(),
        album: None,
        session_id: None,
    }
}
fn service<'a>(
    paths: &'a Paths,
    detector: &'a dyn PlaybackDetector,
    opener: &'a dyn UrlOpener,
    clock: &'a dyn Clock,
) -> RecommendationService<'a> {
    RecommendationService {
        paths,
        detector,
        opener,
        clock,
    }
}

#[test]
fn recommendations_are_private_and_global_cooldown_survives_history_deletion() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let clock = TestClock(AtomicI64::new(1_700_000_000));
    let detector = Detector(PlaybackStatus::Unknown);
    let opener = Opener::default();
    let svc = service(&paths, &detector, &opener, &clock);
    let result = svc.recommend(input("Don't Stop Me Now", "Queen")).unwrap();
    assert_eq!(result.action, "suggested");
    let db = storage::connect(&paths).unwrap();
    let history = storage::list(&db, 10).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].reason, None);
    assert!(
        history[0]
            .url
            .starts_with("https://open.spotify.com/search/")
    );
    storage::clear(&db).unwrap();
    assert_eq!(
        svc.recommend(input("Another", "Artist"))
            .unwrap()
            .rejection_reason
            .as_deref(),
        Some("cooldown_active")
    );
    assert_eq!(opener.0.load(Ordering::SeqCst), 0);
}

#[test]
fn concurrent_sessions_cannot_bypass_the_cooldown() {
    let dir = TempDir::new().unwrap();
    let paths = Arc::new(paths(&dir));
    drop(storage::connect(&paths).unwrap());
    let barrier = Arc::new(Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let paths = Arc::clone(&paths);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                let detector = Detector(PlaybackStatus::Unknown);
                let opener = Opener::default();
                let clock = TestClock(AtomicI64::new(1_700_000_000));
                barrier.wait();
                service(&paths, &detector, &opener, &clock)
                    .recommend(input(&format!("Song {i}"), "Artist"))
                    .unwrap()
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.status == "accepted").count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| r.rejection_reason.as_deref() == Some("cooldown_active"))
            .count(),
        7
    );
    assert_eq!(
        storage::list(&storage::connect(&paths).unwrap(), 20)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn repeated_song_is_rejected_after_cooldown_despite_case_and_whitespace() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let clock = TestClock(AtomicI64::new(1_700_000_000));
    let detector = Detector(PlaybackStatus::Unknown);
    let opener = Opener::default();
    let svc = service(&paths, &detector, &opener, &clock);
    assert_eq!(
        svc.recommend(input("  Blue   Monday ", "NEW ORDER"))
            .unwrap()
            .status,
        "accepted"
    );
    clock.0.fetch_add(1201, Ordering::SeqCst);
    assert_eq!(
        svc.recommend(input("blue monday", "new order"))
            .unwrap()
            .rejection_reason
            .as_deref(),
        Some("duplicate_recommendation")
    );
}

#[test]
fn idle_policy_refuses_to_open_when_media_is_playing_paused_or_unknown() {
    for status in [
        PlaybackStatus::Playing,
        PlaybackStatus::Paused,
        PlaybackStatus::Unknown,
    ] {
        let dir = TempDir::new().unwrap();
        let paths = paths(&dir);
        let mut config = Config::default();
        config.playback.policy = OpeningPolicy::OpenWhenIdle;
        config.playback.automatic_opening_authorized = true;
        config.save(&paths).unwrap();
        let detector = Detector(status);
        let opener = Opener::default();
        let clock = TestClock(AtomicI64::new(1_700_000_000));
        assert_eq!(
            service(&paths, &detector, &opener, &clock)
                .recommend(input("Song", "Artist"))
                .unwrap()
                .action,
            "suggested"
        );
        assert_eq!(opener.0.load(Ordering::SeqCst), 0);
    }
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let mut config = Config::default();
    config.playback.policy = OpeningPolicy::OpenWhenIdle;
    config.playback.automatic_opening_authorized = true;
    config.save(&paths).unwrap();
    let opener = Opener::default();
    let clock = TestClock(AtomicI64::new(1_700_000_000));
    assert_eq!(
        service(&paths, &BrokenDetector, &opener, &clock)
            .recommend(input("Song", "Artist"))
            .unwrap()
            .action,
        "suggested"
    );
    assert_eq!(opener.0.load(Ordering::SeqCst), 0);
}

#[test]
fn agent_cannot_open_ask_before_opening_without_explicit_user_action() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let mut config = Config::default();
    config.playback.policy = OpeningPolicy::AskBeforeOpening;
    config.save(&paths).unwrap();
    let detector = Detector(PlaybackStatus::Stopped);
    let opener = Opener::default();
    let clock = TestClock(AtomicI64::new(1_700_000_000));
    let svc = service(&paths, &detector, &opener, &clock);
    let accepted = svc.recommend(input("Song", "Artist")).unwrap();
    assert_eq!(accepted.action, "confirmation_required");
    assert_eq!(
        svc.open(accepted.id, false)
            .unwrap()
            .rejection_reason
            .as_deref(),
        Some("user_authorization_required")
    );
    assert_eq!(opener.0.load(Ordering::SeqCst), 0);
    assert_eq!(svc.open(accepted.id, true).unwrap().action, "opened");
    assert_eq!(opener.0.load(Ordering::SeqCst), 1);
}

#[test]
fn codex_install_is_idempotent_and_uninstall_preserves_existing_configuration() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let folder = paths.home.join(".codex");
    fs::create_dir_all(&folder).unwrap();
    let config = folder.join("config.toml");
    let instructions = folder.join("AGENTS.md");
    fs::write(
        &config,
        "model = \"example\"\n\n[mcp_servers.other]\ncommand = \"other\"\n",
    )
    .unwrap();
    fs::write(&instructions, "Existing instructions\n").unwrap();
    let adapter = Adapter {
        agent: Agent::Codex,
        paths: &paths,
        executable: Path::new("/opt/promptfm"),
    };
    adapter.install(false).unwrap();
    let first_config = fs::read_to_string(&config).unwrap();
    let first_instructions = fs::read_to_string(&instructions).unwrap();
    adapter.install(false).unwrap();
    assert_eq!(fs::read_to_string(&config).unwrap(), first_config);
    assert_eq!(
        fs::read_to_string(&instructions).unwrap(),
        first_instructions
    );
    adapter.uninstall(false).unwrap();
    let remaining = fs::read_to_string(&config).unwrap();
    assert!(remaining.contains("model = \"example\""));
    assert!(remaining.contains("[mcp_servers.other]"));
    assert!(!remaining.contains("[mcp_servers.promptfm]"));
    assert!(
        fs::read_to_string(instructions)
            .unwrap()
            .contains("Existing instructions")
    );
}

#[test]
fn malformed_agent_configuration_is_not_overwritten() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let folder = paths.home.join(".codex");
    fs::create_dir_all(&folder).unwrap();
    let config = folder.join("config.toml");
    fs::write(&config, "[broken\n").unwrap();
    let adapter = Adapter {
        agent: Agent::Codex,
        paths: &paths,
        executable: Path::new("/opt/promptfm"),
    };
    assert!(adapter.install(false).is_err());
    assert_eq!(fs::read_to_string(config).unwrap(), "[broken\n");
    assert!(!folder.join("AGENTS.md").exists());
}

#[test]
fn selected_frequency_sets_cooldown_when_not_explicitly_configured() {
    for (frequency, minutes) in [("rare", 45), ("occasional", 20), ("frequent", 10)] {
        let dir = TempDir::new().unwrap();
        let paths = paths(&dir);
        fs::create_dir_all(&paths.config_dir).unwrap();
        fs::write(
            paths.config_file(),
            format!("[recommendations]\nfrequency = \"{frequency}\"\n"),
        )
        .unwrap();
        assert_eq!(
            Config::load(&paths)
                .unwrap()
                .recommendations
                .cooldown_minutes,
            minutes
        );
    }
}

#[test]
fn relocating_promptfm_updates_owned_registration_but_preserves_foreign_changes() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let old = Adapter {
        agent: Agent::Codex,
        paths: &paths,
        executable: Path::new("/old/promptfm"),
    };
    old.install(false).unwrap();
    let current = Adapter {
        agent: Agent::Codex,
        paths: &paths,
        executable: Path::new("/new/promptfm"),
    };
    current.install(false).unwrap();
    let file = paths.home.join(".codex/config.toml");
    let updated = fs::read_to_string(&file).unwrap();
    assert!(updated.contains("/new/promptfm"));
    assert!(!updated.contains("/old/promptfm"));
    let foreign = updated.replace("/new/promptfm", "/foreign/program");
    fs::write(&file, &foreign).unwrap();
    assert!(current.uninstall(false).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), foreign);
}

#[cfg(unix)]
#[test]
fn installation_refuses_symbolic_linked_agent_configuration() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let folder = paths.home.join(".codex");
    fs::create_dir_all(&folder).unwrap();
    let target = dir.path().join("target.toml");
    fs::write(&target, "model = \"kept\"\n").unwrap();
    let link = folder.join("config.toml");
    symlink(&target, &link).unwrap();
    let adapter = Adapter {
        agent: Agent::Codex,
        paths: &paths,
        executable: Path::new("/opt/promptfm"),
    };
    assert!(adapter.install(false).is_err());
    assert!(fs::symlink_metadata(link).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(target).unwrap(), "model = \"kept\"\n");
}

struct RevokingDetector<'a>(&'a Paths);
impl PlaybackDetector for RevokingDetector<'_> {
    fn detect(&self) -> Result<PlaybackStatus> {
        let mut current = Config::load(self.0)?;
        current.enabled = false;
        current.save(self.0)?;
        Ok(PlaybackStatus::Stopped)
    }
}

#[test]
fn revoking_permission_while_playback_is_checked_prevents_opening() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let mut config = Config::default();
    config.playback.policy = OpeningPolicy::OpenWhenIdle;
    config.playback.automatic_opening_authorized = true;
    config.save(&paths).unwrap();
    let detector = RevokingDetector(&paths);
    let opener = Opener::default();
    let clock = TestClock(AtomicI64::new(1_700_000_000));
    let result = service(&paths, &detector, &opener, &clock)
        .recommend(input("Song", "Artist"))
        .unwrap();
    assert_eq!(result.action, "suggested");
    assert_eq!(opener.0.load(Ordering::SeqCst), 0);
}
