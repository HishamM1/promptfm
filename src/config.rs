use crate::providers::Provider;
use anyhow::{Context, Result, bail};
use chrono::{Local, NaiveTime};
use directories::{BaseDirs, ProjectDirs};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub home: PathBuf,
    pub state_dir: Option<PathBuf>,
}

impl Paths {
    pub fn discover(override_dir: Option<PathBuf>) -> Result<Self> {
        let base = BaseDirs::new().context("Cannot locate your home directory")?;
        if let Some(root) = override_dir {
            let root = std::path::absolute(root).context("Cannot resolve state directory")?;
            return Ok(Self {
                config_dir: root.join("config"),
                data_dir: root.join("data"),
                home: root.join("agents"),
                state_dir: Some(root),
            });
        }
        let project = ProjectDirs::from("", "", "promptfm")
            .context("Cannot locate configuration directory")?;
        Ok(Self {
            config_dir: project.config_dir().into(),
            data_dir: project.data_local_dir().into(),
            home: base.home_dir().into(),
            state_dir: None,
        })
    }
    pub fn mcp_args(&self) -> Result<Vec<String>> {
        let mut args = Vec::new();
        if let Some(root) = &self.state_dir {
            args.push("--state-dir".into());
            args.push(
                root.to_str()
                    .context("State directory must be valid UTF-8 for MCP registration")?
                    .into(),
            );
        }
        args.push("mcp".into());
        Ok(args)
    }
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }
    pub fn database(&self) -> PathBuf {
        self.data_dir.join("history.sqlite3")
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, clap::ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OpeningPolicy {
    #[default]
    SuggestOnly,
    AskBeforeOpening,
    OpenWhenIdle,
    AlwaysOpen,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, clap::ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Rare,
    #[default]
    Occasional,
    Frequent,
}
impl Frequency {
    pub fn cooldown(self) -> u32 {
        match self {
            Self::Rare => 45,
            Self::Occasional => 20,
            Self::Frequent => 10,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub enabled: bool,
    pub music: Music,
    pub recommendations: Recommendations,
    pub playback: Playback,
    pub quiet_hours: QuietHours,
    pub privacy: Privacy,
    pub agents: BTreeMap<String, bool>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            enabled: true,
            music: Music::default(),
            recommendations: Recommendations::default(),
            playback: Playback::default(),
            quiet_hours: QuietHours::default(),
            privacy: Privacy::default(),
            agents: BTreeMap::new(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Music {
    pub provider: Provider,
    pub storefront: String,
    pub favorite_genres: Vec<String>,
    pub preferred_languages: Vec<String>,
    pub allow_explicit: bool,
    pub instrumental_only: bool,
}
impl Default for Music {
    fn default() -> Self {
        Self {
            provider: Provider::Spotify,
            storefront: "us".into(),
            favorite_genres: vec![],
            preferred_languages: vec!["en".into()],
            allow_explicit: true,
            instrumental_only: false,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Recommendations {
    pub frequency: Frequency,
    pub cooldown_minutes: u32,
    pub minimum_user_turns: u32,
    pub prevent_duplicates: bool,
    pub duplicate_window_days: u32,
    pub retention_days: u32,
}
impl<'de> Deserialize<'de> for Recommendations {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            frequency: Option<Frequency>,
            cooldown_minutes: Option<u32>,
            minimum_user_turns: Option<u32>,
            prevent_duplicates: Option<bool>,
            duplicate_window_days: Option<u32>,
            retention_days: Option<u32>,
        }
        let fields = Fields::deserialize(deserializer)?;
        let defaults = Self::default();
        let frequency = fields.frequency.unwrap_or(defaults.frequency);
        Ok(Self {
            frequency,
            cooldown_minutes: fields
                .cooldown_minutes
                .unwrap_or_else(|| frequency.cooldown()),
            minimum_user_turns: fields
                .minimum_user_turns
                .unwrap_or(defaults.minimum_user_turns),
            prevent_duplicates: fields
                .prevent_duplicates
                .unwrap_or(defaults.prevent_duplicates),
            duplicate_window_days: fields
                .duplicate_window_days
                .unwrap_or(defaults.duplicate_window_days),
            retention_days: fields.retention_days.unwrap_or(defaults.retention_days),
        })
    }
}
impl Default for Recommendations {
    fn default() -> Self {
        Self {
            frequency: Frequency::Occasional,
            cooldown_minutes: 20,
            minimum_user_turns: 5,
            prevent_duplicates: true,
            duplicate_window_days: 7,
            retention_days: 90,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Playback {
    pub policy: OpeningPolicy,
    pub automatic_opening_authorized: bool,
    pub respect_paused_media: bool,
    pub respect_unknown_status: bool,
}
impl Default for Playback {
    fn default() -> Self {
        Self {
            policy: OpeningPolicy::SuggestOnly,
            automatic_opening_authorized: false,
            respect_paused_media: true,
            respect_unknown_status: true,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QuietHours {
    pub enabled: bool,
    pub start: String,
    pub end: String,
}
impl Default for QuietHours {
    fn default() -> Self {
        Self {
            enabled: false,
            start: "00:00".into(),
            end: "08:00".into(),
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Privacy {
    pub store_reasons: bool,
    pub telemetry: bool,
    pub store_conversations: bool,
}

impl Config {
    pub fn load(paths: &Paths) -> Result<Self> {
        let path = paths.config_file();
        match fs::read_to_string(&path) {
            Ok(text) => {
                let config: Self = toml::from_str(&text).with_context(|| {
                    format!(
                        "Malformed configuration at {}; file was preserved",
                        path.display()
                    )
                })?;
                config.validate()?;
                Ok(config)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("Cannot read {}", path.display())),
        }
    }
    pub fn validate(&self) -> Result<()> {
        if self.version != 1 {
            bail!(
                "Unsupported configuration version {}; expected 1. No migration is necessary for version 1",
                self.version
            );
        }
        if self.privacy.telemetry || self.privacy.store_conversations {
            bail!("Telemetry and conversation storage are unsupported and must remain false");
        }
        if matches!(
            self.playback.policy,
            OpeningPolicy::AlwaysOpen | OpeningPolicy::OpenWhenIdle
        ) && !self.playback.automatic_opening_authorized
        {
            bail!(
                "Automatic opening requires explicit authorization; use promptfm config --policy ... --consent-auto-open"
            );
        }
        if self.music.storefront.len() != 2
            || !self
                .music
                .storefront
                .bytes()
                .all(|x| x.is_ascii_lowercase())
        {
            bail!("Apple storefront must be two lowercase ASCII letters");
        }
        if self.recommendations.cooldown_minutes == 0
            || self.recommendations.cooldown_minutes > 10080
        {
            bail!("Cooldown must be between 1 and 10080 minutes");
        }
        if self.recommendations.retention_days == 0
            || self.recommendations.retention_days > 3650
            || self.recommendations.duplicate_window_days > 3650
        {
            bail!(
                "History retention must be 1–3650 days; duplicate window must be at most 3650 days"
            );
        }
        if !self.playback.respect_paused_media || !self.playback.respect_unknown_status {
            bail!(
                "The MVP always respects paused and unknown media; both respect settings must remain true"
            );
        }
        for text in self
            .music
            .favorite_genres
            .iter()
            .chain(&self.music.preferred_languages)
        {
            if text.len() > 100 || text.chars().any(char::is_control) {
                bail!(
                    "Music preferences must contain at most 100 bytes without control characters"
                );
            }
        }
        if self.music.favorite_genres.len() > 30 || self.music.preferred_languages.len() > 30 {
            bail!("At most 30 genres and languages are allowed");
        }
        self.quiet_hours.times()?;
        Ok(())
    }
    pub fn save(&self, paths: &Paths) -> Result<()> {
        let _guard = control_lock(paths)?;
        self.write(paths)
    }
    pub fn update<T>(
        paths: &Paths,
        persist: bool,
        update: impl FnOnce(&mut Self, Option<&ControlLock>) -> Result<T>,
    ) -> Result<T> {
        Self::update_with_rollback(paths, persist, update, |_| Ok(()))
    }
    pub fn update_with_rollback<T>(
        paths: &Paths,
        persist: bool,
        update: impl FnOnce(&mut Self, Option<&ControlLock>) -> Result<T>,
        rollback: impl FnOnce(Option<&ControlLock>) -> Result<()>,
    ) -> Result<T> {
        let guard = if persist {
            Some(control_lock(paths)?)
        } else {
            None
        };
        let mut config = Self::load(paths)?;
        let result = update(&mut config, guard.as_ref()).and_then(|result| {
            if persist {
                config.write(paths)?;
            }
            Ok(result)
        });
        if result.is_err()
            && persist
            && let Err(rollback_error) = rollback(guard.as_ref())
        {
            return result
                .with_context(|| format!("Integration rollback failed: {rollback_error:#}"));
        }
        result
    }
    fn write(&self, paths: &Paths) -> Result<()> {
        self.validate()?;
        atomic_write(
            &paths.config_file(),
            toml::to_string_pretty(self)?.as_bytes(),
        )
    }
}
impl QuietHours {
    fn times(&self) -> Result<(NaiveTime, NaiveTime)> {
        Ok((
            NaiveTime::parse_from_str(&self.start, "%H:%M")
                .context("Quiet hours start must be HH:MM")?,
            NaiveTime::parse_from_str(&self.end, "%H:%M")
                .context("Quiet hours end must be HH:MM")?,
        ))
    }
    pub fn contains(&self, now: NaiveTime) -> Result<bool> {
        if !self.enabled {
            return Ok(false);
        }
        let (start, end) = self.times()?;
        Ok(if start == end {
            true
        } else if start < end {
            now >= start && now < end
        } else {
            now >= start || now < end
        })
    }
    pub fn active(&self) -> Result<bool> {
        self.contains(Local::now().time())
    }
}
pub fn private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("Cannot create {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
pub struct ControlLock {
    _file: File,
    config_dir: PathBuf,
}
impl ControlLock {
    pub(crate) fn protects(&self, paths: &Paths) -> bool {
        self.config_dir == paths.config_dir
    }
}
pub fn control_lock(paths: &Paths) -> Result<ControlLock> {
    private_dir(&paths.config_dir)?;
    let path = paths.config_dir.join("control.lock");
    refuse_symlink(&path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    file.lock()
        .context("Cannot lock PromptFM configuration and opening controls")?;
    Ok(ControlLock {
        _file: file,
        config_dir: paths.config_dir.clone(),
    })
}
pub fn refuse_symlink(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => bail!(
            "Refusing to replace symbolic link {}; manage its target explicitly",
            path.display()
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("Cannot inspect {}", path.display())),
    }
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    refuse_symlink(path)?;
    let parent = path.parent().context("File has no parent directory")?;
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    refuse_symlink(path)?;
    temporary
        .persist(path)
        .map_err(|e| e.error)
        .with_context(|| format!("Cannot atomically write {}", path.display()))?;
    Ok(())
}
