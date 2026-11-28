use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use dialoguer::{Confirm, Input, MultiSelect, Select};
use promptfm::{
    agents::{Adapter, Agent, AgentAdapter, FileChange, rollback_changes},
    config::{Config, ControlLock, Frequency, OpeningPolicy, Paths},
    playback::{NativeOpener, PlaybackDetector, SystemPlayback},
    providers::{MusicProvider, Provider},
    recommendation::{Clock, RecommendationService, SystemClock},
    storage,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    io::{self, IsTerminal},
    path::PathBuf,
};

#[derive(Parser)]
#[command(name = "promptfm", version, about = "Your code has a soundtrack.")]
struct Cli {
    #[arg(long, global = true)]
    json: bool,
    #[arg(
        long,
        global = true,
        help = "Use an isolated state directory (including fixture agent homes)"
    )]
    state_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Install(InstallArgs),
    Uninstall(UninstallArgs),
    Status,
    Doctor,
    Config(ConfigArgs),
    Pause,
    Resume,
    History {
        #[arg(long,default_value_t=20,value_parser=clap::value_parser!(u32).range(1..=1000))]
        limit: u32,
        #[arg(long)]
        clear: bool,
        #[arg(long, requires = "clear")]
        yes: bool,
    },
    Wrapped {
        #[arg(long, default_value = "promptfm-wrapped.svg")]
        output: PathBuf,
    },
    OpenLast,
    Replay,
    Like,
    Dislike,
    Test,
    Mcp,
}
#[derive(Args)]
struct InstallArgs {
    #[arg(long, value_enum, conflicts_with = "all")]
    agent: Vec<Agent>,
    #[arg(long)]
    all: bool,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    non_interactive: bool,
    #[command(flatten)]
    preferences: Preferences,
}
#[derive(Args)]
struct UninstallArgs {
    #[arg(long, value_enum)]
    agent: Vec<Agent>,
    #[arg(long)]
    dry_run: bool,
}
#[derive(Args, Default)]
struct Preferences {
    #[arg(long, value_enum)]
    provider: Option<Provider>,
    #[arg(long, value_enum)]
    frequency: Option<Frequency>,
    #[arg(long, value_enum)]
    policy: Option<OpeningPolicy>,
    #[arg(long)]
    consent_auto_open: bool,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=10080))]
    cooldown_minutes: Option<u32>,
    #[arg(long, value_delimiter = ',')]
    genres: Option<Vec<String>>,
}
impl Preferences {
    fn specified(&self) -> bool {
        self.provider.is_some()
            || self.frequency.is_some()
            || self.policy.is_some()
            || self.consent_auto_open
            || self.cooldown_minutes.is_some()
            || self.genres.is_some()
    }
}
#[derive(Args)]
struct ConfigArgs {
    #[command(subcommand)]
    command: Option<ConfigCommand>,
    #[command(flatten)]
    preferences: Preferences,
}
#[derive(Subcommand)]
enum ConfigCommand {
    Show,
}
fn configure(config: &mut Config, preferences: &Preferences) -> Result<bool> {
    let mut changed = false;
    if let Some(provider) = preferences.provider {
        config.music.provider = provider;
        changed = true;
    }
    if let Some(frequency) = preferences.frequency {
        config.recommendations.frequency = frequency;
        config.recommendations.cooldown_minutes = frequency.cooldown();
        changed = true;
    }
    if let Some(cooldown) = preferences.cooldown_minutes {
        config.recommendations.cooldown_minutes = cooldown;
        changed = true;
    }
    if let Some(genres) = &preferences.genres {
        config.music.favorite_genres = genres.clone();
        changed = true;
    }
    if let Some(policy) = preferences.policy {
        if matches!(
            policy,
            OpeningPolicy::AlwaysOpen | OpeningPolicy::OpenWhenIdle
        ) && !preferences.consent_auto_open
        {
            bail!(
                "Automatic opening can interrupt playback and does not guarantee playback starts. Repeat with --consent-auto-open to explicitly authorize this policy."
            );
        }
        config.playback.policy = policy;
        config.playback.automatic_opening_authorized = preferences.consent_auto_open
            && matches!(
                policy,
                OpeningPolicy::AlwaysOpen | OpeningPolicy::OpenWhenIdle
            );
        changed = true;
    } else if preferences.consent_auto_open {
        bail!("--consent-auto-open requires --policy open-when-idle or --policy always-open");
    }
    config.validate()?;
    Ok(changed)
}
fn onboarding(current: &Config) -> Result<Preferences> {
    let mut config = current.clone();
    eprintln!("♫ PromptFM\nYour code has a soundtrack.\n");
    let providers = [
        Provider::Spotify,
        Provider::YoutubeMusic,
        Provider::AppleMusic,
        Provider::Deezer,
        Provider::Tidal,
        Provider::Youtube,
        Provider::Anghami,
    ];
    let labels = [
        "Spotify",
        "YouTube Music",
        "Apple Music",
        "Deezer (search route unverified)",
        "TIDAL (search route unverified)",
        "YouTube",
        "Anghami",
    ];
    config.music.provider = providers[Select::new()
        .with_prompt("Choose your music platform")
        .items(labels)
        .default(
            providers
                .iter()
                .position(|provider| *provider == current.music.provider)
                .context("Configured music provider is unavailable")?,
        )
        .interact()?];
    let policies = [
        OpeningPolicy::SuggestOnly,
        OpeningPolicy::AskBeforeOpening,
        OpeningPolicy::OpenWhenIdle,
        OpeningPolicy::AlwaysOpen,
    ];
    let index = Select::new()
        .with_prompt("What should happen when music is recommended?")
        .items([
            "Suggest only",
            "Ask before opening (authorize with promptfm open-last)",
            "Open automatically only when playback is confirmed stopped",
            "Open automatically regardless of playback",
        ])
        .default(
            policies
                .iter()
                .position(|policy| *policy == current.playback.policy)
                .context("Configured opening policy is unavailable")?,
        )
        .interact()?;
    config.playback.policy = policies[index];
    config.playback.automatic_opening_authorized = if index >= 2
        && config.playback.policy == current.playback.policy
        && current.playback.automatic_opening_authorized
    {
        true
    } else if index >= 2 {
        Confirm::new().with_prompt("Opening a link may interrupt media and does not guarantee playback. Authorize automatic opening?").default(false).interact()?
    } else {
        false
    };
    if index >= 2 && !config.playback.automatic_opening_authorized {
        config.playback.policy = OpeningPolicy::SuggestOnly;
    }
    let frequencies = [Frequency::Rare, Frequency::Occasional, Frequency::Frequent];
    let frequency = frequencies[Select::new()
        .with_prompt("How frequently?")
        .items([
            "Rarely (45 minutes)",
            "Occasionally (20 minutes)",
            "Frequently (10 minutes)",
        ])
        .default(
            frequencies
                .iter()
                .position(|frequency| *frequency == current.recommendations.frequency)
                .context("Configured recommendation frequency is unavailable")?,
        )
        .interact()?];
    config.recommendations.frequency = frequency;
    if frequency != current.recommendations.frequency {
        config.recommendations.cooldown_minutes = frequency.cooldown();
    }
    let genres: String = Input::new()
        .with_prompt("Favorite genres, comma-separated (optional)")
        .with_initial_text(current.music.favorite_genres.join(", "))
        .allow_empty(true)
        .interact_text()?;
    config.music.favorite_genres = genres
        .split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect();
    config.validate()?;
    let policy_changed = config.playback.policy != current.playback.policy
        || config.playback.automatic_opening_authorized
            != current.playback.automatic_opening_authorized;
    Ok(Preferences {
        provider: (config.music.provider != current.music.provider)
            .then_some(config.music.provider),
        frequency: (frequency != current.recommendations.frequency).then_some(frequency),
        policy: policy_changed.then_some(config.playback.policy),
        consent_auto_open: policy_changed && config.playback.automatic_opening_authorized,
        cooldown_minutes: (config.recommendations.cooldown_minutes
            != current.recommendations.cooldown_minutes)
            .then_some(config.recommendations.cooldown_minutes),
        genres: (config.music.favorite_genres != current.music.favorite_genres)
            .then_some(config.music.favorite_genres),
    })
}
fn status(paths: &Paths, executable: &std::path::Path) -> Value {
    let agents: Vec<_> = Agent::ALL
        .into_iter()
        .map(|agent| {
            let adapter = Adapter {
                agent,
                paths,
                executable,
            };
            match adapter.status() {
                Ok(status) => json!(status),
                Err(error) => json!({"agent":agent,"error":error.to_string()}),
            }
        })
        .collect();
    json!({"agents":agents,"config_path":paths.config_file(),"history_path":paths.database()})
}
fn update_integrations<T>(
    paths: &Paths,
    persist: bool,
    update: impl FnOnce(&mut Config, Option<&ControlLock>, &mut Vec<FileChange>) -> Result<T>,
) -> Result<T> {
    let changes = RefCell::new(Vec::new());
    Config::update_with_rollback(
        paths,
        persist,
        |config, guard| update(config, guard, &mut changes.borrow_mut()),
        |guard| rollback_changes(&changes.borrow(), paths, guard),
    )
}
fn install(
    paths: &Paths,
    executable: &std::path::Path,
    args: InstallArgs,
    json_output: bool,
) -> Result<Value> {
    let interactive = !args.non_interactive
        && !json_output
        && io::stdin().is_terminal()
        && args.agent.is_empty()
        && !args.all;
    let detected: Vec<_> = Agent::ALL
        .into_iter()
        .filter(|agent| {
            Adapter {
                agent: *agent,
                paths,
                executable,
            }
            .detect()
            .is_ok_and(|status| status.supported && status.detected)
        })
        .collect();
    let mut interactive_preferences = None;
    let selected = if interactive {
        if detected.is_empty() {
            bail!(
                "No supported coding agent detected. Install Claude Code, Codex, Antigravity, OpenCode v2, or Gemini CLI, or use the manual MCP guide."
            );
        }
        let labels: Vec<_> = detected.iter().map(|a| a.name()).collect();
        let indexes = MultiSelect::new()
            .with_prompt("Which detected agents would you like to connect?")
            .items(&labels)
            .defaults(&vec![true; labels.len()])
            .interact()?;
        interactive_preferences = Some(onboarding(&Config::load(paths)?)?);
        indexes
            .into_iter()
            .map(|index| detected[index])
            .collect::<Vec<_>>()
    } else if args.agent.is_empty() {
        detected
    } else {
        args.agent
    };
    if selected.is_empty() {
        bail!(
            "No agents selected. Use --agent claude, --agent codex, --agent agy, --agent opencode, or --agent gemini."
        );
    }
    update_integrations(paths, !args.dry_run, |config, guard, journal| {
        if let Some(preferences) = &interactive_preferences {
            configure(config, preferences)?;
        }
        configure(config, &args.preferences)?;
        for agent in &selected {
            if !agent.supported() {
                bail!(
                    "{} integration is not implemented; use the manual MCP guide",
                    agent.name()
                );
            }
            if !args.dry_run && which::which(agent.executable()).is_err() {
                bail!(
                    "{} executable '{}' was not found on PATH; install it before connecting",
                    agent.name(),
                    agent.executable()
                );
            }
            Adapter {
                agent: *agent,
                paths,
                executable,
            }
            .install(true)?;
        }
        let mut changed = vec![];
        for agent in selected {
            let changes = Adapter {
                agent,
                paths,
                executable,
            }
            .install_locked(args.dry_run, guard)?;
            for change in &changes {
                changed.push(json!({"path":change.path,"operation":"merge PromptFM MCP registration or managed instructions"}));
            }
            if !args.dry_run {
                journal.extend(changes);
            }
            config.agents.insert(agent.name().into(), true);
        }
        Ok(
            json!({"status":if args.dry_run{"dry_run"}else{"installed"},"changes":changed,"config_path":paths.config_file(),"provider":config.music.provider,"opening_policy":config.playback.policy,"managed_instructions":if args.dry_run{Some(promptfm::agents::INSTRUCTIONS)}else{None},"mcp_registration":{"command":executable,"args":paths.mcp_args()?},"message":"Keep coding. The music will find you. Restart your agent and approve its normal MCP trust prompt; permissions were not granted automatically."}),
        )
    })
}
#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_writer(io::stderr)
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .init();
    let json_output = cli.json && !matches!(&cli.command, Command::Mcp);
    if let Err(error) = run(cli).await {
        if json_output {
            println!("{}", json!({"status":"error","message":error.to_string()}));
        } else {
            eprintln!("promptfm: {error:#}");
        }
        std::process::exit(1);
    }
}
async fn run(cli: Cli) -> Result<()> {
    let paths = Paths::discover(cli.state_dir)?;
    let executable =
        std::env::current_exe().context("Cannot determine absolute executable path")?;
    let service = RecommendationService {
        paths: &paths,
        detector: &SystemPlayback,
        opener: &NativeOpener,
        clock: &SystemClock,
    };
    let output = match cli.command {
        Command::Mcp => {
            promptfm::mcp::run(paths).await?;
            return Ok(());
        }
        Command::Install(args) => install(&paths, &executable, args, cli.json)?,
        Command::Uninstall(args) => {
            update_integrations(&paths, !args.dry_run, |config, guard, journal| {
                let selected = if args.agent.is_empty() {
                    Agent::ALL
                        .into_iter()
                        .filter(|a| a.supported() && config.agents.get(a.name()) == Some(&true))
                        .collect()
                } else {
                    args.agent
                };
                for agent in &selected {
                    Adapter {
                        agent: *agent,
                        paths: &paths,
                        executable: &executable,
                    }
                    .uninstall(true)?;
                }
                let mut changed = vec![];
                for agent in selected {
                    let changes = (Adapter {
                        agent,
                        paths: &paths,
                        executable: &executable,
                    })
                    .uninstall_locked(args.dry_run, guard)?;
                    for change in &changes {
                        changed.push(json!({"path":change.path}));
                    }
                    if !args.dry_run {
                        journal.extend(changes);
                    }
                    config.agents.remove(agent.name());
                }
                Ok(
                    json!({"status":if args.dry_run{"dry_run"}else{"uninstalled"},"changes":changed,"message":"Local preferences and history were retained."}),
                )
            })?
        }
        Command::Status => {
            let mut value = status(&paths, &executable);
            value["recommendation_status"] = serde_json::to_value(service.status()?)?;
            value
        }
        Command::Doctor => {
            let configuration = Config::load(&paths)?;
            json!({"status":"diagnostics","configuration_valid":true,"enabled":configuration.enabled,"playback":SystemPlayback.detect().unwrap_or(promptfm::playback::PlaybackStatus::Unknown),"integration":status(&paths,&executable),"limitations":["Agent registration is checked locally; a live host MCP session is not exercised.","Linux requires playerctl; macOS currently reports unknown; Windows checks participating GSMTC sessions.","Unavailable or incomplete media visibility reports unknown; no detector currently establishes system-wide idle.","Opening a URL never verifies playback."]})
        }
        Command::Config(args) => {
            let interactive_preferences = if args.command.is_none()
                && !args.preferences.specified()
                && !cli.json
                && io::stdin().is_terminal()
            {
                Some(onboarding(&Config::load(&paths)?)?)
            } else {
                None
            };
            if args.command.is_some()
                || (!args.preferences.specified() && interactive_preferences.is_none())
            {
                json!({"config_path":paths.config_file(),"config":Config::load(&paths)?})
            } else {
                Config::update(&paths, true, |config, _guard| {
                    if let Some(preferences) = &interactive_preferences {
                        configure(config, preferences)?;
                    }
                    configure(config, &args.preferences)?;
                    Ok(json!({"config_path":paths.config_file(),"config":config}))
                })?
            }
        }
        Command::Pause | Command::Resume => {
            let enabled = matches!(cli.command, Command::Resume);
            Config::update(&paths, true, |config, _guard| {
                config.enabled = enabled;
                Ok(json!({"enabled":enabled}))
            })?
        }
        Command::History { limit, clear, yes } => {
            let config = Config::load(&paths)?;
            let connection = storage::connect(&paths)?;
            storage::expire(
                &connection,
                config.recommendations.retention_days,
                config.recommendations.duplicate_window_days,
                SystemClock.now(),
            )?;
            if clear {
                if !yes {
                    bail!(
                        "History deletion requires --clear --yes. Cooldown state will remain enforced."
                    );
                }
                storage::clear(&connection)?;
                json!({"status":"history_deleted"})
            } else {
                json!(storage::list(&connection, limit)?)
            }
        }
        Command::OpenLast | Command::Replay => serde_json::to_value(service.open(None, true)?)?,
        Command::Wrapped { output } => serde_json::to_value(promptfm::wrapped::export(
            &paths,
            &output,
            SystemClock.now(),
        )?)?,
        Command::Like | Command::Dislike => {
            let value = if matches!(cli.command, Command::Like) {
                "like"
            } else {
                "dislike"
            };
            let config = Config::load(&paths)?;
            let connection = storage::connect(&paths)?;
            storage::expire(
                &connection,
                config.recommendations.retention_days,
                config.recommendations.duplicate_window_days,
                SystemClock.now(),
            )?;
            let entry = storage::last(&connection)?;
            storage::feedback(&connection, entry.id, value)?;
            json!({"id":entry.id,"feedback":value})
        }
        Command::Test => {
            let config = Config::load(&paths)?;
            json!({"status":"ok","provider":config.music.provider,"sample_search_url":config.music.provider.build_search_url("Don't Stop Me Now","Queen",&config.music.storefront)?.as_str(),"message":"Configuration and URL generation passed. No music was opened and no recommendation was stored."})
        }
    };
    if cli.json {
        println!("{}", serde_json::to_string(&output)?);
    } else {
        println!("{}", serde_json::to_string_pretty(&output)?);
    }
    Ok(())
}
