use crate::{
    config::{Config, OpeningPolicy, Paths, control_lock},
    playback::{PlaybackDetector, PlaybackStatus, UrlOpener},
    providers::MusicProvider,
    storage,
};
use anyhow::{Context, Result};
use chrono::{Local, TimeZone, Utc};
use rusqlite::{TransactionBehavior, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecommendationInput {
    pub song: String,
    pub artist: String,
    pub mood: String,
    pub reason: String,
    pub album: Option<String>,
    pub session_id: Option<String>,
}
impl RecommendationInput {
    pub fn validate(&self) -> Result<()> {
        for (name, text, limit) in [
            ("song", self.song.as_str(), 300),
            ("artist", self.artist.as_str(), 300),
            ("mood", self.mood.as_str(), 100),
            ("reason", self.reason.as_str(), 500),
        ] {
            validate_text(name, text, limit)?;
        }
        if let Some(album) = &self.album {
            validate_text("album", album, 300)?;
        }
        if let Some(session) = &self.session_id {
            validate_text("session_id", session, 100)?;
        }
        Ok(())
    }
}
#[derive(Debug, thiserror::Error)]
#[error("{field} must contain 1–{limit} bytes without control characters")]
struct InvalidText {
    field: String,
    limit: usize,
}
fn validate_text(name: &str, text: &str, limit: usize) -> Result<()> {
    if text.trim().is_empty()
        || text.len() > limit
        || text.chars().any(|c| {
            c.is_control() || matches!(c,'\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return Err(InvalidText {
            field: name.into(),
            limit,
        }
        .into());
    }
    Ok(())
}
pub fn normalized(text: &str) -> String {
    storage::normalized_identity(text)
}
pub trait Clock: Send + Sync {
    fn now(&self) -> i64;
}
pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> i64 {
        Utc::now().timestamp()
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct RecommendationResult {
    pub status: String,
    pub id: Option<i64>,
    pub song: Option<String>,
    pub artist: Option<String>,
    pub provider: Option<String>,
    pub url: Option<String>,
    pub link_type: &'static str,
    pub action: String,
    pub playback_status: PlaybackStatus,
    pub rejection_reason: Option<String>,
    pub message: String,
}
impl RecommendationResult {
    fn rejected(reason: &str, message: &str) -> Self {
        Self {
            status: "rejected".into(),
            id: None,
            song: None,
            artist: None,
            provider: None,
            url: None,
            link_type: "search",
            action: "skipped".into(),
            playback_status: PlaybackStatus::Unknown,
            rejection_reason: Some(reason.into()),
            message: message.into(),
        }
    }
}
#[derive(Serialize)]
pub struct RecommendationStatus {
    pub permitted: bool,
    pub reason: Option<String>,
    pub retry_after_seconds: i64,
}
pub struct RecommendationService<'a> {
    pub paths: &'a Paths,
    pub detector: &'a dyn PlaybackDetector,
    pub opener: &'a dyn UrlOpener,
    pub clock: &'a dyn Clock,
}
impl RecommendationService<'_> {
    fn restriction(
        &self,
        config: &Config,
        connection: &rusqlite::Connection,
        now: i64,
    ) -> Result<RecommendationStatus> {
        let reason = if !config.enabled {
            Some("paused")
        } else {
            let local_time = Local
                .timestamp_opt(now, 0)
                .single()
                .context("Clock returned an invalid timestamp")?
                .time();
            if config.quiet_hours.contains(local_time)? {
                Some("quiet_hours")
            } else {
                None
            }
        };
        if let Some(reason) = reason {
            return Ok(RecommendationStatus {
                permitted: false,
                reason: Some(reason.into()),
                retry_after_seconds: 0,
            });
        }
        let cooldown = i64::from(config.recommendations.cooldown_minutes) * 60;
        let remaining = storage::cooldown_timestamp(connection)?
            .map(|last| last.saturating_add(cooldown).saturating_sub(now).max(0))
            .unwrap_or(0);
        Ok(RecommendationStatus {
            permitted: remaining == 0,
            reason: if remaining > 0 {
                Some("cooldown_active".into())
            } else {
                None
            },
            retry_after_seconds: remaining,
        })
    }
    pub fn status(&self) -> Result<RecommendationStatus> {
        let config = Config::load(self.paths)?;
        let connection = storage::connect(self.paths)?;
        let now = self.clock.now();
        storage::expire(
            &connection,
            config.recommendations.retention_days,
            config.recommendations.duplicate_window_days,
            now,
        )?;
        self.restriction(&config, &connection, now)
    }
    fn playback(&self) -> PlaybackStatus {
        match self.detector.detect() {
            Ok(status) => status,
            Err(error) => {
                tracing::warn!(error_type=%error,"Media detection failed; treating playback as unknown");
                PlaybackStatus::Unknown
            }
        }
    }
    fn opening_action(
        &self,
        config: &Config,
        url: &url::Url,
        manual: bool,
    ) -> Result<(String, PlaybackStatus, String)> {
        if manual {
            return Ok(match self.opener.open(url) {
                Ok(()) => (
                    "opened".into(),
                    PlaybackStatus::Unknown,
                    "Opened the music search link. Playback is not verified.".into(),
                ),
                Err(_) => (
                    "failed".into(),
                    PlaybackStatus::Unknown,
                    "The operating system could not open the music link.".into(),
                ),
            });
        }
        let status = self.playback();
        let rechecked = if config.playback.policy == OpeningPolicy::OpenWhenIdle
            && status == PlaybackStatus::Stopped
        {
            self.playback()
        } else {
            status
        };
        let _guard = control_lock(self.paths)?;
        let current = Config::load(self.paths)?;
        let local_time = Local
            .timestamp_opt(self.clock.now(), 0)
            .single()
            .context("Clock returned an invalid timestamp")?
            .time();
        let initially_authorized = config.playback.automatic_opening_authorized
            && matches!(
                config.playback.policy,
                OpeningPolicy::AlwaysOpen | OpeningPolicy::OpenWhenIdle
            );
        let permitted = current.enabled
            && !current.quiet_hours.contains(local_time)?
            && initially_authorized
            && current.playback.automatic_opening_authorized
            && match current.playback.policy {
                OpeningPolicy::SuggestOnly | OpeningPolicy::AskBeforeOpening => false,
                OpeningPolicy::OpenWhenIdle => {
                    config.playback.policy == OpeningPolicy::OpenWhenIdle
                        && rechecked == PlaybackStatus::Stopped
                }
                OpeningPolicy::AlwaysOpen => true,
            };
        if !permitted {
            let action = if current.playback.policy == OpeningPolicy::AskBeforeOpening {
                "confirmation_required"
            } else {
                "suggested"
            };
            return Ok((
                action.into(),
                rechecked,
                "Music link ready; current permissions, pause, quiet hours, and playback restrictions were respected. Use promptfm open-last to open explicitly.".into(),
            ));
        }
        Ok(match self.opener.open(url) {
            Ok(()) => (
                "opened".into(),
                rechecked,
                "Opened the music search link. Playback is not verified.".into(),
            ),
            Err(_) => (
                "failed".into(),
                rechecked,
                "The operating system could not open the music link.".into(),
            ),
        })
    }
    pub fn recommend(&self, input: RecommendationInput) -> Result<RecommendationResult> {
        if input.validate().is_err() {
            return Ok(RecommendationResult::rejected(
                "invalid_input",
                "Input failed length or control-character validation",
            ));
        }
        let mut connection = storage::connect(self.paths)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let guard = control_lock(self.paths)?;
        let config = Config::load(self.paths)?;
        let now = self.clock.now();
        storage::expire(
            &transaction,
            config.recommendations.retention_days,
            config.recommendations.duplicate_window_days,
            now,
        )?;
        let status = self.restriction(&config, &transaction, now)?;
        if let Some(reason) = status.reason {
            transaction.commit()?;
            return Ok(RecommendationResult::rejected(
                &reason,
                "Continue coding without a recommendation.",
            ));
        }
        if config.recommendations.prevent_duplicates {
            let song = normalized(&input.song);
            let artist = normalized(&input.artist);
            let duplicate: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM duplicate_fingerprints WHERE fingerprint=?1 AND timestamp>=?2) OR EXISTS(SELECT 1 FROM history WHERE normalized_song=?3 AND normalized_artist=?4 AND timestamp>=?2)",
                params![
                    storage::fingerprint(&song, &artist),
                    now.saturating_sub(i64::from(config.recommendations.duplicate_window_days) * 86400),
                    song,
                    artist,
                ],
                |row| row.get(0),
            )?;
            if duplicate {
                transaction.commit()?;
                return Ok(RecommendationResult::rejected(
                    "duplicate_recommendation",
                    "This song was recently recommended.",
                ));
            }
        }
        let url = config.music.provider.build_search_url(
            input.song.trim(),
            input.artist.trim(),
            &config.music.storefront,
        )?;
        transaction.execute("INSERT INTO history(song,artist,album,provider,url,mood,reason,timestamp,action,session_id,normalized_song,normalized_artist) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'pending',?9,?10,?11)",params![input.song.trim(),input.artist.trim(),input.album,serde_json::to_string(&config.music.provider)?,url.as_str(),input.mood,if config.privacy.store_reasons {Some(input.reason.as_str())}else{None},now,input.session_id,normalized(&input.song),normalized(&input.artist)])?;
        let id = transaction.last_insert_rowid();
        storage::record_fingerprint(
            &transaction,
            &normalized(&input.song),
            &normalized(&input.artist),
            now,
        )?;
        transaction.execute("INSERT INTO state(key,value) VALUES('last_recommendation',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[now])?;
        transaction.commit()?;
        drop(guard);
        let (action, playback_status, message) = self.opening_action(&config, &url, false)?;
        connection.execute(
            "UPDATE history SET action=?1 WHERE id=?2",
            params![action, id],
        )?;
        Ok(RecommendationResult {
            status: "accepted".into(),
            id: Some(id),
            song: Some(input.song.trim().into()),
            artist: Some(input.artist.trim().into()),
            provider: Some(config.music.provider.name().into()),
            url: Some(url.into()),
            link_type: "search",
            action,
            playback_status,
            rejection_reason: None,
            message,
        })
    }
    pub fn open(&self, id: Option<i64>, manual: bool) -> Result<RecommendationResult> {
        let config = Config::load(self.paths)?;
        let connection = storage::connect(self.paths)?;
        storage::expire(
            &connection,
            config.recommendations.retention_days,
            config.recommendations.duplicate_window_days,
            self.clock.now(),
        )?;
        let entry = if let Some(id) = id {
            storage::find(&connection, id)?
        } else {
            storage::last(&connection)?
        };
        if !manual && !config.enabled {
            return Ok(RecommendationResult::rejected(
                "paused",
                "PromptFM is paused.",
            ));
        }
        if !manual
            && matches!(
                config.playback.policy,
                OpeningPolicy::SuggestOnly | OpeningPolicy::AskBeforeOpening
            )
        {
            return Ok(RecommendationResult::rejected(
                "user_authorization_required",
                "Use promptfm open-last to authorize opening locally.",
            ));
        }
        if !manual && config.quiet_hours.active()? {
            return Ok(RecommendationResult::rejected(
                "quiet_hours",
                "Quiet hours are active.",
            ));
        }
        if !manual {
            let reserved = connection.execute("UPDATE history SET action='pending' WHERE id=?1 AND action IN ('suggested','confirmation_required','failed')", [entry.id])?;
            if reserved == 0 {
                return Ok(RecommendationResult::rejected(
                    "already_opened_or_pending",
                    "This recommendation was already opened or is being processed. Use promptfm replay for an explicit replay.",
                ));
            }
        }
        let url = entry.provider.build_search_url(
            &entry.song,
            &entry.artist,
            &config.music.storefront,
        )?;
        let (action, playback_status, message) = self.opening_action(&config, &url, manual)?;
        connection.execute(
            "UPDATE history SET action=?1 WHERE id=?2",
            params![action, entry.id],
        )?;
        Ok(RecommendationResult {
            status: "accepted".into(),
            id: Some(entry.id),
            song: Some(entry.song),
            artist: Some(entry.artist),
            provider: Some(entry.provider.name().into()),
            url: Some(url.into()),
            link_type: "search",
            action,
            playback_status,
            rejection_reason: None,
            message,
        })
    }
}
