#[cfg(target_os = "linux")]
#[test]
fn concurrent_pause_and_preference_update_preserve_both_changes() {
    use promptfm::config::{Config, Paths, control_lock};
    use std::{
        fs,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    let directory = tempfile::TempDir::new().unwrap();
    let paths = Paths::discover(Some(directory.path().to_path_buf())).unwrap();
    Config::default().save(&paths).unwrap();
    let guard = control_lock(&paths).unwrap();
    let mut pause = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args(["--state-dir"])
        .arg(directory.path())
        .args(["--json", "pause"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut preferences = Command::new(env!("CARGO_BIN_EXE_promptfm"))
        .args(["--state-dir"])
        .arg(directory.path())
        .args(["--json", "config", "--genres", "jazz"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut both_waiting = false;
    while Instant::now() < deadline {
        both_waiting = [pause.id(), preferences.id()].iter().all(|id| {
            fs::read_dir(format!("/proc/{id}/fd"))
                .unwrap()
                .filter_map(Result::ok)
                .any(|entry| {
                    fs::read_link(entry.path()).ok() == Some(paths.config_dir.join("control.lock"))
                })
        });
        if both_waiting {
            break;
        }
        std::thread::yield_now();
    }
    drop(guard);
    if !both_waiting {
        pause.kill().unwrap();
        preferences.kill().unwrap();
    }
    let paused = pause.wait_with_output().unwrap();
    let configured = preferences.wait_with_output().unwrap();
    assert!(
        both_waiting,
        "Both commands must reach the held configuration lock"
    );
    assert!(paused.status.success(), "{paused:?}");
    assert!(configured.status.success(), "{configured:?}");
    let final_config = Config::load(&paths).unwrap();
    assert!(
        !final_config.enabled && final_config.music.favorite_genres == ["jazz"],
        "Concurrent pause and preference changes must both survive: enabled={}, genres={:?}",
        final_config.enabled,
        final_config.music.favorite_genres
    );
}
