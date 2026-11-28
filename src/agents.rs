use crate::config::{ControlLock, Paths, atomic_write, control_lock, refuse_symlink};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use toml_edit::{DocumentMut, Item, Table, value};

pub const INSTRUCTIONS: &str = include_str!("../assets/agent-instructions.md");
const START: &str = "<!-- PROMPTFM:START -->";
const END: &str = "<!-- PROMPTFM:END -->";
#[derive(Clone, Copy, Debug, Serialize, clap::ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    Claude,
    Codex,
    Agy,
    Opencode,
    Gemini,
    Cursor,
    Copilot,
}
impl Agent {
    pub const ALL: [Self; 7] = [
        Self::Claude,
        Self::Codex,
        Self::Agy,
        Self::Opencode,
        Self::Gemini,
        Self::Cursor,
        Self::Copilot,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Agy => "agy",
            Self::Opencode => "opencode",
            Self::Gemini => "gemini",
            Self::Cursor => "cursor",
            Self::Copilot => "copilot",
        }
    }
    pub fn executable(self) -> &'static str {
        match self {
            Self::Cursor => "agent",
            _ => self.name(),
        }
    }
    pub fn supported(self) -> bool {
        matches!(
            self,
            Self::Claude | Self::Codex | Self::Agy | Self::Opencode | Self::Gemini
        )
    }
    fn files(self, paths: &Paths) -> Result<(PathBuf, PathBuf)> {
        Ok(match self {
            Self::Claude => (
                paths.home.join(".claude.json"),
                paths.home.join(".claude/CLAUDE.md"),
            ),
            Self::Codex => (
                paths.home.join(".codex/config.toml"),
                paths.home.join(".codex/AGENTS.md"),
            ),
            Self::Agy => (
                paths.home.join(".gemini/config/mcp_config.json"),
                paths.home.join(".gemini/config/AGENTS.md"),
            ),
            Self::Gemini => gemini_files(paths)?,
            Self::Opencode => {
                let directory = if paths.state_dir.is_some() {
                    paths.home.join(".config/opencode")
                } else {
                    if std::env::var_os("OPENCODE_CONFIG_DIR").is_some() {
                        bail!(
                            "OPENCODE_CONFIG_DIR is set; automatic integration cannot verify its precedence, so use manual MCP integration"
                        );
                    }
                    match std::env::var_os("XDG_CONFIG_HOME") {
                        Some(root) => {
                            let root = PathBuf::from(root);
                            if !root.is_absolute() {
                                bail!(
                                    "XDG_CONFIG_HOME must be an absolute path for OpenCode integration"
                                );
                            }
                            root.join("opencode")
                        }
                        None => paths.home.join(".config/opencode"),
                    }
                };
                let json = directory.join("opencode.json");
                let jsonc = directory.join("opencode.jsonc");
                refuse_symlink(&json)?;
                refuse_symlink(&jsonc)?;
                if json.try_exists()? && jsonc.try_exists()? {
                    bail!(
                        "Both OpenCode JSON and JSONC configuration files exist; resolve their precedence before connecting PromptFM"
                    );
                }
                (
                    if jsonc.try_exists()? { jsonc } else { json },
                    directory.join("AGENTS.md"),
                )
            }
            _ => bail!(
                "{} integration is not implemented; use the manual MCP guide",
                self.name()
            ),
        })
    }
}
fn gemini_files(paths: &Paths) -> Result<(PathBuf, PathBuf)> {
    let home = if paths.state_dir.is_some() {
        paths.home.clone()
    } else {
        match std::env::var_os("GEMINI_CLI_HOME").filter(|value| !value.is_empty()) {
            Some(home) => {
                std::path::absolute(home).context("Cannot resolve GEMINI_CLI_HOME directory")?
            }
            None => paths.home.clone(),
        }
    };
    let directory = home.join(".gemini");
    Ok((directory.join("settings.json"), directory.join("GEMINI.md")))
}
fn gemini_loads_instructions(text: &str) -> Result<bool> {
    let document: Value = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(text).context("Malformed Gemini CLI JSON; file preserved")?
    };
    match document.get("context") {
        None => Ok(true),
        Some(context) => {
            Ok(context
                .as_object()
                .is_some_and(|context| match context.get("fileName") {
                    None => true,
                    Some(Value::String(name)) => name == "GEMINI.md",
                    Some(Value::Array(names)) => {
                        names.iter().all(Value::is_string)
                            && names.iter().any(|name| name.as_str() == Some("GEMINI.md"))
                    }
                    _ => false,
                }))
        }
    }
}
#[derive(Debug, Serialize)]
pub struct IntegrationStatus {
    pub agent: Agent,
    pub detected: bool,
    pub executable: Option<PathBuf>,
    pub supported: bool,
    pub registered: bool,
    pub instructions_installed: bool,
    pub config_path: Option<PathBuf>,
    pub message: String,
}
#[derive(Debug, Serialize)]
pub struct FileChange {
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: Option<String>,
}
pub fn rollback_changes(
    changes: &[FileChange],
    paths: &Paths,
    guard: Option<&ControlLock>,
) -> Result<()> {
    if !guard.is_some_and(|guard| guard.protects(paths)) {
        bail!("Integration rollback requires the matching PromptFM control lock");
    }
    let mut failures = Vec::new();
    for change in changes.iter().rev() {
        let result = (|| {
            if read_optional(&change.path)?.as_deref() != change.after.as_deref() {
                bail!(
                    "File changed outside PromptFM; preserving {}",
                    change.path.display()
                );
            }
            match &change.before {
                Some(text) => atomic_write(&change.path, text.as_bytes()),
                None => fs::remove_file(&change.path).map_err(Into::into),
            }
        })();
        if let Err(error) = result {
            failures.push(format!("{}: {error:#}", change.path.display()));
        }
    }
    if !failures.is_empty() {
        bail!("{}", failures.join("; "));
    }
    Ok(())
}
pub trait AgentAdapter {
    fn name(&self) -> &str;
    fn detect(&self) -> Result<IntegrationStatus>;
    fn status(&self) -> Result<IntegrationStatus>;
    fn install(&self, dry_run: bool) -> Result<Vec<FileChange>>;
    fn uninstall(&self, dry_run: bool) -> Result<Vec<FileChange>>;
}
pub struct Adapter<'a> {
    pub agent: Agent,
    pub paths: &'a Paths,
    pub executable: &'a Path,
}
fn read_optional(path: &Path) -> Result<Option<String>> {
    refuse_symlink(path)?;
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("Cannot read {}", path.display())),
    }
}
fn section_range(text: &str) -> Result<Option<std::ops::Range<usize>>> {
    let starts: Vec<_> = text.match_indices(START).collect();
    let ends: Vec<_> = text.match_indices(END).collect();
    match (starts.as_slice(), ends.as_slice()) {
        ([], []) => Ok(None),
        ([(start, _)], [(end, _)]) if end > start => Ok(Some(*start..end + END.len())),
        _ => bail!("Malformed or duplicate PromptFM instruction markers; file preserved"),
    }
}
fn instructions(text: &str, remove: bool) -> Result<String> {
    let replacement = if remove {
        String::new()
    } else {
        format!("{START}\n{INSTRUCTIONS}{END}")
    };
    match section_range(text)? {
        Some(range) => {
            let mut result = text.to_string();
            result.replace_range(range, &replacement);
            Ok(result)
        }
        None if remove => Ok(text.into()),
        None => Ok(format!(
            "{text}{}{replacement}\n",
            if text.is_empty() || text.ends_with('\n') {
                ""
            } else {
                "\n"
            }
        )),
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ownership {
    registrations: BTreeMap<String, Value>,
    #[serde(default)]
    created_instructions: BTreeMap<String, String>,
}
impl Adapter<'_> {
    fn registration(&self) -> Result<Value> {
        if self.agent == Agent::Opencode {
            let mut command = vec![
                self.executable
                    .to_str()
                    .context("Executable path must be valid UTF-8")?
                    .to_string(),
            ];
            command.extend(self.paths.mcp_args()?);
            return Ok(json!({"type":"local","command":command}));
        }
        Ok(json!({"command":self.executable,"args":self.paths.mcp_args()?}))
    }
    fn verify_version(&self) -> Result<()> {
        if self.agent != Agent::Opencode {
            return Ok(());
        }
        let executable = which::which(self.agent.executable())
            .context("OpenCode must be installed to verify its configuration version")?;
        let output = crate::playback::bounded_output(Command::new(executable).arg("--version"))?
            .context("OpenCode version detection timed out; configuration preserved")?;
        let version = std::str::from_utf8(&output.stdout)
            .context("OpenCode version output is not valid UTF-8")?;
        let is_v2 = output.status.success()
            && version.split_whitespace().any(|part| {
                let mut components = part.trim_start_matches('v').split('.');
                components.next() == Some("2")
                    && components.next().is_some_and(|minor| {
                        !minor.is_empty()
                            && minor.chars().all(|character| character.is_ascii_digit())
                    })
            });
        if !is_v2 {
            bail!(
                "PromptFM supports the OpenCode v2 configuration schema only; could not verify OpenCode major version 2"
            );
        }
        Ok(())
    }
    fn json_edit(&self, text: &str, remove: bool, owned: Option<&Value>) -> Result<String> {
        let registration = self.registration()?;
        let mut document: Value = if text.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(text)
                .context("Malformed agent JSON or unsupported JSONC syntax; file preserved")?
        };
        let root = document
            .as_object_mut()
            .context("Agent configuration must be an object")?;
        let server_key = if self.agent == Agent::Opencode {
            "servers"
        } else {
            "mcpServers"
        };
        let parent = if self.agent == Agent::Opencode {
            if !root.contains_key("mcp") {
                if remove {
                    return Ok(text.into());
                }
                root.insert("mcp".into(), json!({}));
            }
            let mcp = root
                .get_mut("mcp")
                .and_then(Value::as_object_mut)
                .context("OpenCode mcp must be an object")?;
            if mcp.values().any(|entry| {
                entry.as_object().is_some_and(|entry| {
                    entry.contains_key("type") || entry.contains_key("command")
                })
            }) {
                bail!(
                    "OpenCode V1-style MCP entries found; migrate the configuration to V2 before connecting PromptFM"
                );
            }
            mcp
        } else {
            root
        };
        if !parent.contains_key(server_key) {
            if remove {
                return Ok(text.into());
            }
            parent.insert(server_key.into(), json!({}));
        }
        let servers = parent
            .get_mut(server_key)
            .and_then(Value::as_object_mut)
            .context("MCP servers must be an object")?;
        if let Some(existing) = servers.get("promptfm")
            && existing != &registration
            && Some(existing) != owned
        {
            bail!("A conflicting promptfm MCP server exists; configuration preserved");
        }
        if remove {
            servers.remove("promptfm");
        } else {
            servers.insert("promptfm".into(), registration);
        }
        Ok(format!("{}\n", serde_json::to_string_pretty(&document)?))
    }
    fn toml_edit(&self, text: &str, remove: bool, owned: Option<&Value>) -> Result<String> {
        let registration = self.registration()?;
        let mut document = text
            .parse::<DocumentMut>()
            .context("Malformed agent TOML; file preserved")?;
        if document.get("mcp_servers").is_none() {
            if remove {
                return Ok(text.into());
            }
            document["mcp_servers"] = Item::Table(Table::new());
        }
        let servers = document["mcp_servers"]
            .as_table_mut()
            .context("mcp_servers must be a TOML table")?;
        let command = self
            .executable
            .to_str()
            .context("Executable path must be valid UTF-8")?;
        if let Some(existing) = servers.get("promptfm") {
            let table = existing
                .as_table()
                .context("Conflicting promptfm MCP configuration")?;
            let existing_command = table.get("command").and_then(Item::as_str);
            let existing_args = table.get("args").and_then(Item::as_array);
            let same = table.len() == 2
                && [Some(registration), owned.cloned()]
                    .into_iter()
                    .flatten()
                    .any(|registration| {
                        existing_command == registration.get("command").and_then(Value::as_str)
                            && existing_args.is_some_and(|args| {
                                registration
                                    .get("args")
                                    .and_then(Value::as_array)
                                    .is_some_and(|expected| {
                                        args.len() == expected.len()
                                            && args.iter().zip(expected).all(
                                                |(actual, expected)| {
                                                    actual.as_str() == expected.as_str()
                                                },
                                            )
                                    })
                            })
                    });
            if !same {
                bail!("A conflicting promptfm MCP server exists; configuration preserved");
            }
        }
        if remove {
            servers.remove("promptfm");
        } else {
            let mut server = Table::new();
            server.insert("command", value(command));
            let mut args = toml_edit::Array::new();
            for arg in self.paths.mcp_args()? {
                args.push(arg);
            }
            server.insert("args", value(args));
            servers.insert("promptfm", Item::Table(server));
        }
        Ok(document.to_string())
    }
    fn changes(&self, remove: bool) -> Result<Vec<FileChange>> {
        if !remove {
            self.verify_version()?;
        }
        let ownership_path = self.paths.config_dir.join("integrations.json");
        let ownership_before = read_optional(&ownership_path)?;
        let mut ownership: Ownership = match &ownership_before {
            Some(text) => serde_json::from_str(text)
                .context("Malformed PromptFM integration ownership record; files preserved")?,
            None => Ownership::default(),
        };
        let owned = ownership.registrations.get(self.agent.name());
        let (config_path, instructions_path) = self.agent.files(self.paths)?;
        let before = read_optional(&config_path)?;
        if self.agent == Agent::Gemini
            && !remove
            && !gemini_loads_instructions(before.as_deref().unwrap_or(""))?
        {
            bail!(
                "Gemini CLI context.fileName does not include GEMINI.md or is invalid; files preserved. Add GEMINI.md to the configured context files or use the manual MCP guide."
            );
        }
        let after = if self.agent == Agent::Codex {
            self.toml_edit(before.as_deref().unwrap_or(""), remove, owned)?
        } else {
            self.json_edit(before.as_deref().unwrap_or(""), remove, owned)?
        };
        let instruction_before = read_optional(&instructions_path)?;
        if self.agent == Agent::Opencode
            && !remove
            && instruction_before.is_none()
            && let Some(fallback) = read_optional(&self.paths.home.join(".claude/CLAUDE.md"))?
            && !instructions(&fallback, true)?.trim().is_empty()
        {
            bail!(
                "OpenCode currently falls back to global Claude instructions; create an OpenCode AGENTS.md containing those instructions before connecting PromptFM, or use manual integration"
            );
        }
        let created_instruction = ownership.created_instructions.get(self.agent.name());
        let instruction_after = if remove
            && (instruction_before.is_none()
                || (self.agent == Agent::Opencode
                    && created_instruction.is_some()
                    && created_instruction == instruction_before.as_ref()))
        {
            None
        } else {
            Some(instructions(
                instruction_before.as_deref().unwrap_or(""),
                remove,
            )?)
        };
        if self.agent == Agent::Opencode {
            if remove {
                ownership.created_instructions.remove(self.agent.name());
            } else if (instruction_before.is_none()
                || created_instruction == instruction_before.as_ref())
                && let Some(text) = &instruction_after
            {
                ownership
                    .created_instructions
                    .insert(self.agent.name().into(), text.clone());
            }
        }
        let mut changes = vec![];
        if before.as_deref().unwrap_or("") != after {
            changes.push(FileChange {
                path: config_path,
                before,
                after: Some(after),
            });
        }
        if instruction_before != instruction_after {
            changes.push(FileChange {
                path: instructions_path,
                before: instruction_before,
                after: instruction_after,
            });
        }
        if remove {
            ownership.registrations.remove(self.agent.name());
        } else {
            ownership
                .registrations
                .insert(self.agent.name().into(), self.registration()?);
        }
        let ownership_after = format!("{}\n", serde_json::to_string_pretty(&ownership)?);
        if ownership_before.as_deref() != Some(ownership_after.as_str())
            && (!remove || ownership_before.is_some())
        {
            changes.push(FileChange {
                path: ownership_path,
                before: ownership_before,
                after: Some(ownership_after),
            });
        }
        Ok(changes)
    }
    pub fn install_locked(
        &self,
        dry_run: bool,
        guard: Option<&ControlLock>,
    ) -> Result<Vec<FileChange>> {
        self.apply_locked(false, dry_run, guard)
    }
    pub fn uninstall_locked(
        &self,
        dry_run: bool,
        guard: Option<&ControlLock>,
    ) -> Result<Vec<FileChange>> {
        self.apply_locked(true, dry_run, guard)
    }
    fn apply(&self, remove: bool, dry_run: bool) -> Result<Vec<FileChange>> {
        let guard = if dry_run {
            None
        } else {
            Some(control_lock(self.paths)?)
        };
        self.apply_locked(remove, dry_run, guard.as_ref())
    }
    fn apply_locked(
        &self,
        remove: bool,
        dry_run: bool,
        guard: Option<&ControlLock>,
    ) -> Result<Vec<FileChange>> {
        if !dry_run && !guard.is_some_and(|guard| guard.protects(self.paths)) {
            bail!("Agent changes require the matching PromptFM control lock");
        }
        let changes = self.changes(remove)?;
        if !dry_run {
            for (index, change) in changes.iter().enumerate() {
                let result = (|| match &change.after {
                    Some(text) => atomic_write(&change.path, text.as_bytes()),
                    None => {
                        if read_optional(&change.path)? != change.before {
                            bail!(
                                "File changed outside PromptFM; preserving {}",
                                change.path.display()
                            );
                        }
                        fs::remove_file(&change.path).map_err(Into::into)
                    }
                })();
                if let Err(error) = result {
                    if let Err(rollback_error) =
                        rollback_changes(&changes[..index], self.paths, guard)
                    {
                        return Err(error).with_context(|| {
                            format!("Integration rollback failed: {rollback_error:#}")
                        });
                    }
                    return Err(error);
                }
            }
        }
        Ok(changes)
    }
}
impl AgentAdapter for Adapter<'_> {
    fn name(&self) -> &str {
        self.agent.name()
    }
    fn detect(&self) -> Result<IntegrationStatus> {
        let executable = which::which(self.agent.executable()).ok();
        let version_error = self.verify_version().err();
        Ok(IntegrationStatus {
            agent: self.agent,
            detected: executable.is_some(),
            executable,
            supported: self.agent.supported() && version_error.is_none(),
            registered: false,
            instructions_installed: false,
            config_path: None,
            message: if let Some(error) = version_error {
                format!("{error:#}")
            } else if self.agent.supported() {
                "Supported file integration; host trust approval remains your responsibility."
                    .into()
            } else {
                "Manual MCP integration only; executable detection is advisory.".into()
            },
        })
    }
    fn status(&self) -> Result<IntegrationStatus> {
        let mut status = self.detect()?;
        if !self.agent.supported() {
            return Ok(status);
        }
        let (config, instructions_path) = self.agent.files(self.paths)?;
        status.config_path = Some(config.clone());
        let mut instructions_active = true;
        if let Some(text) = read_optional(&config)? {
            if self.agent == Agent::Gemini {
                instructions_active = gemini_loads_instructions(&text)?;
            }
            let existing = if self.agent == Agent::Codex {
                let doc: toml::Value = toml::from_str(&text).context("Malformed agent TOML")?;
                doc.get("mcp_servers")
                    .and_then(|servers| servers.get("promptfm"))
                    .map(serde_json::to_value)
                    .transpose()?
            } else {
                let doc: Value = serde_json::from_str(&text).context("Malformed agent JSON")?;
                let servers = if self.agent == Agent::Opencode {
                    doc.get("mcp").and_then(|mcp| mcp.get("servers"))
                } else {
                    doc.get("mcpServers")
                };
                servers.and_then(|servers| servers.get("promptfm")).cloned()
            };
            if let Some(existing) = existing {
                let ownership: Ownership =
                    match read_optional(&self.paths.config_dir.join("integrations.json"))? {
                        Some(text) => serde_json::from_str(&text)
                            .context("Malformed PromptFM integration ownership record")?,
                        None => Ownership::default(),
                    };
                status.registered = existing == self.registration()?
                    || Some(&existing) == ownership.registrations.get(self.agent.name());
                if !status.registered {
                    status.message =
                        "A conflicting promptfm MCP server exists; configuration preserved.".into();
                }
            }
        }
        if let Some(text) = read_optional(&instructions_path)? {
            status.instructions_installed = instructions_active && section_range(&text)?.is_some();
        }
        if !instructions_active {
            status.registered = false;
            status.message = "Gemini CLI context.fileName does not load GEMINI.md; PromptFM is disconnected. Uninstall remains available to remove its managed files.".into();
        }
        Ok(status)
    }
    fn install(&self, dry_run: bool) -> Result<Vec<FileChange>> {
        self.apply(false, dry_run)
    }
    fn uninstall(&self, dry_run: bool) -> Result<Vec<FileChange>> {
        self.apply(true, dry_run)
    }
}
