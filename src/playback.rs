use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
    Unknown,
}
pub trait PlaybackDetector: Send + Sync {
    fn detect(&self) -> Result<PlaybackStatus>;
}
pub trait UrlOpener: Send + Sync {
    fn open(&self, url: &url::Url) -> Result<()>;
}
pub struct NativeOpener;
impl UrlOpener for NativeOpener {
    fn open(&self, url: &url::Url) -> Result<()> {
        open::that(url.as_str()).context("The operating system could not open the music link")
    }
}
pub struct SystemPlayback;
impl PlaybackDetector for SystemPlayback {
    fn detect(&self) -> Result<PlaybackStatus> {
        #[cfg(target_os = "linux")]
        {
            let executable = match which::which("playerctl") {
                Ok(path) => path,
                Err(_) => return Ok(PlaybackStatus::Unknown),
            };
            let output =
                bounded_output(Command::new(executable).args(["--all-players", "status"]))?;
            let Some(output) = output else {
                return Ok(PlaybackStatus::Unknown);
            };
            if !output.status.success() {
                return Ok(PlaybackStatus::Unknown);
            }
            let text = String::from_utf8(output.stdout)?;
            let statuses: Vec<_> = text.lines().map(str::trim).collect();
            if statuses.contains(&"Playing") {
                return Ok(PlaybackStatus::Playing);
            }
            if statuses.contains(&"Paused") {
                return Ok(PlaybackStatus::Paused);
            }
        }
        #[cfg(target_os = "windows")]
        match windows_playback() {
            Ok(status) => return Ok(status),
            Err(error) => tracing::debug!(%error, "Windows media sessions could not be inspected"),
        }
        Ok(PlaybackStatus::Unknown)
    }
}

#[cfg(target_os = "windows")]
fn windows_playback() -> Result<PlaybackStatus> {
    use std::{
        future::{Future, IntoFuture},
        pin::pin,
        task::{Context as TaskContext, Poll, Waker},
    };
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };

    let started = Instant::now();
    let timeout = Duration::from_secs(2);
    let operation = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?;
    let mut future = pin!(operation.clone().into_future());
    let mut context = TaskContext::from_waker(Waker::noop());
    let manager = loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(result) => break result?,
            Poll::Pending if started.elapsed() >= timeout => {
                if let Err(error) = operation.Cancel() {
                    tracing::debug!(%error, "Timed-out Windows media request could not be cancelled");
                }
                return Ok(PlaybackStatus::Unknown);
            }
            Poll::Pending => thread::sleep(Duration::from_millis(10)),
        }
    };
    let sessions = manager.GetSessions()?;
    let mut paused = false;
    let mut incomplete = false;
    for index in 0..sessions.Size()? {
        if started.elapsed() >= timeout {
            return Ok(PlaybackStatus::Unknown);
        }
        let status = sessions
            .GetAt(index)
            .and_then(|session| session.GetPlaybackInfo())
            .and_then(|info| info.PlaybackStatus());
        match status {
            Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing) => {
                return Ok(PlaybackStatus::Playing);
            }
            Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused) => paused = true,
            Ok(_) => {}
            Err(error) => {
                incomplete = true;
                tracing::debug!(%error, "A Windows media session could not be inspected");
            }
        }
    }
    Ok(if paused && !incomplete {
        PlaybackStatus::Paused
    } else {
        PlaybackStatus::Unknown
    })
}

pub fn bounded_output(command: &mut Command) -> Result<Option<std::process::Output>> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let started = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            return Ok(Some(child.wait_with_output()?));
        }
        if started.elapsed() > Duration::from_secs(2) {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(10));
    }
}
