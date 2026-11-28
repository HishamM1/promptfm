<img src="site/assets/favicon.svg" alt="PromptFM logo" width="64" height="64">

# PromptFM

**Your code has a soundtrack.**

PromptFM lets your existing coding agent choose music that fits a meaningful moment in your session. The agent chooses a real song; a local Rust CLI enforces preferences, cooldowns, duplicate prevention, and permission to open its search link.

There is no extra model, AI API key, backend, telemetry, or conversation upload. Your coding agent continues launching normally. PromptFM runs as its stdio MCP subprocess and does not need a daemon.

This is an early MVP. The core and local configuration adapters are implemented; live coding-agent sessions and native playback on macOS and Windows still need validation on their respective systems. See the limitations below before enabling automatic opening.

![PromptFM landing page showing a coding session and its song recommendation](site/assets/readme-hero.webp)

Explore your coding mood in the [interactive preview](https://promptfm.hishammedhat.com/), then make an album-style card to share. It runs entirely in your browser and needs no installation or account.

![PromptFM interactive coding mood picker and album artwork](site/assets/readme-mood.webp)

## Quick start

Install a prebuilt binary without a Rust toolchain using Homebrew, Scoop, or the [latest GitHub Release](https://github.com/HishamM1/promptfm/releases/latest).

### Homebrew — macOS and Linux

```sh
brew install HishamM1/promptfm/promptfm
```

This uses the project's [Homebrew tap](https://github.com/HishamM1/homebrew-promptfm). The formula has passed native macOS installation and version checks.

### Scoop — Windows x64

```powershell
scoop bucket add promptfm https://github.com/HishamM1/promptfm
scoop install promptfm
```

The project's custom bucket is available. Its manifest and release checksum are validated; a native Scoop installation is not yet verified.

### Shell installer — Linux and macOS

```sh
curl -fsSL https://github.com/HishamM1/promptfm/releases/latest/download/install.sh | sh
promptfm install
promptfm doctor
```

The installer verifies the downloaded archive's SHA-256 checksum and installs to `~/.local/bin`. Add that directory to your `PATH` if needed. Linux binaries require glibc 2.34 or newer. On Windows x64, download the [latest ZIP and checksum](https://github.com/HishamM1/promptfm/releases/latest), verify the ZIP with `Get-FileHash`, extract it into a permanent folder, and add that folder to your user `PATH`.

### Build from source

To build from this source checkout instead:

```sh
cargo install --path . --locked
promptfm install
promptfm doctor
```

Interactive installation selects detected agents, a provider, opening policy, frequency, and optional genres. The default is **suggest only**. Restart your coding agent and complete its normal MCP trust prompts. Installation never grants agent permissions.

Non-interactive example:

```sh
promptfm install --agent codex --non-interactive --provider spotify --frequency occasional --policy suggest-only
```

Repeat `--agent` to connect several agents, or use `--all` to connect all detected supported agents. The selected executable must be on `PATH`. Preview changes without writing files:

```sh
promptfm install --agent codex --dry-run --json
```

Winget is [submitted for review](https://github.com/microsoft/winget-pkgs/pull/491906) and is not in the catalog yet. Cargo registry and Chocolatey publication are pending publisher credentials; their registry install commands are not available yet. The Chocolatey package has passed native Windows installation and removal checks.

## How recommendations work

The installer adds a canonical instruction section and an MCP server entry to each selected agent. At a natural milestone, the agent selects a song and submits its title, artist, mood, and concise reason to `recommend_song`.

PromptFM validates that input, loads local preferences, checks pause and quiet hours, then uses a SQLite transaction to enforce a global cooldown and normalized duplicate detection across simultaneous agents. It generates a provider search URL and applies the opening policy. Accepted songs and the resulting action enter local history. A rejected recommendation should remain silent in the coding response.

The instructions ask the agent to wait at least five user messages and avoid automation or structured outputs. Those behavioral rules rely on the host agent: PromptFM does not inspect transcripts or count turns. Local cooldown enforcement works independently of the model.

For a coding task that appears likely to take a while, the agent may offer one calm companion track: ambient, instrumental, or a little lounge/elevator music. It follows the same message minimum, cooldown, preferences, opt-out, and opening permissions. The agent does not predict a finish time or schedule music interruptions.

## Supported agents

| Agent | Installation adapter | Files managed in the default home directory |
|---|---|---|
| Claude Code (`claude`) | Implemented; live session unverified | `.claude.json`, `.claude/CLAUDE.md` |
| Codex CLI (`codex`) | Implemented; live session unverified | `.codex/config.toml`, `.codex/AGENTS.md` |
| Antigravity CLI (`agy`) | Implemented against current documented paths; live session unverified | `.gemini/config/mcp_config.json`, `.gemini/config/AGENTS.md` |
| OpenCode v2 (`opencode`) | Implemented; live session unverified | `.config/opencode/opencode.json` or existing `.jsonc`, `.config/opencode/AGENTS.md` |
| Gemini CLI (`gemini`) | Implemented against current documented paths; live session unverified | `.gemini/settings.json`, `.gemini/GEMINI.md` |
| Cursor CLI, Copilot CLI | Automatic installation unsupported | Use manual MCP integration |
| Other MCP-compatible agents | Manual integration | Follow the host's documentation |

Adapters register an absolute binary path, merge the PromptFM server entry, and add a section delimited by `<!-- PROMPTFM:START -->` and `<!-- PROMPTFM:END -->`. Repeated installation is supported. Conflicting server entries, malformed configuration, and malformed markers produce errors rather than replacement. JSON formatting may change during a merge; unrelated values are retained. TOML editing preserves unrelated entries and formatting where possible.

Gemini CLI registration leaves `trust` unset, so its normal tool confirmation remains enabled. The adapter accepts strict JSON settings and rejects JSONC comments or other unparseable content without modifying it. It honors `GEMINI_CLI_HOME` by managing the `.gemini` directory beneath that root; `--state-dir` always keeps agent files inside its isolated directory. When `context.fileName` is configured, it must be `GEMINI.md` or a list including `GEMINI.md`; other context filenames block installation before any integration files change and require manual integration. Changing this setting later reports the integration as disconnected while uninstall remains available.

Uninstall removes PromptFM registration and managed instructions while retaining local preferences and history. If you move the installed binary, reinstall to update a registration whose ownership is recorded locally. Unrecognized or modified registrations are treated as conflicts. Agent environment overrides such as `CODEX_HOME` and `CLAUDE_CONFIG_DIR` are not handled by the adapters. Codex override instructions may take precedence over the installed file. Older Antigravity documentation uses different directories; verify your installed version before relying on automatic configuration.

OpenCode installation requires a verified major version 2. V1 installations and V1-style MCP entries are refused. Existing JSONC configuration with comments or trailing commas is preserved and rejected; use manual integration rather than removing its formatting. If both `opencode.json` and `opencode.jsonc` exist, resolve their precedence before installation. If OpenCode uses unrelated global Claude instructions as a fallback, installation refuses to shadow them; migrate those instructions explicitly or use manual integration. A fallback containing only PromptFM-managed instructions is safe. Uninstall removes an unchanged `AGENTS.md` created by PromptFM and preserves externally edited files. `XDG_CONFIG_HOME` is respected; `OPENCODE_CONFIG_DIR` requires manual integration because its precedence is not handled. Explicit isolated state directories ignore those host overrides.

Integration references: [Claude Code settings](https://code.claude.com/docs/en/settings), [Codex configuration](https://github.com/openai/codex/blob/main/docs/config.md), [Antigravity MCP](https://antigravity.google/docs/mcp), [Antigravity rules](https://antigravity.google/docs/rules), [OpenCode configuration](https://opencode.ai/docs/config), [OpenCode MCP](https://opencode.ai/docs/mcp-servers), [Gemini CLI MCP](https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md), [Gemini CLI context](https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/gemini-md.md).

### Manual MCP integration

Run `promptfm --help` to confirm the binary works. Configure your host to launch the absolute path to that binary with the sole argument `mcp`, using its stdio MCP format. For hosts with the common JSON schema:

```json
{
  "mcpServers": {
    "promptfm": {
      "command": "/absolute/path/to/promptfm",
      "args": ["mcp"]
    }
  }
}
```

On Windows use the full native path to `promptfm.exe` and escape backslashes in JSON. The path above is a placeholder, not an executable supplied by this repository. Use the configuration format documented by your host; the example is not universal.

Copy the contents of [assets/agent-instructions.md](assets/agent-instructions.md) into an instruction file the host actually loads. Keep its existing instructions, approve only the normal host MCP trust prompts, and restart the host. The host must support MCP tools and follow instructions for spontaneous recommendations to occur.

The server exposes only `recommend_song`, `get_preferences`, `get_recent_recommendations`, `get_recommendation_status`, and `open_recommendation`. Stdout is reserved for MCP; diagnostics go to stderr. No arbitrary URL, command, or filesystem tool is exposed.

## Commands

```sh
promptfm install --agent claude
promptfm install --agent codex
promptfm install --agent agy
promptfm install --agent gemini
promptfm install --all --non-interactive
promptfm uninstall --agent codex
promptfm uninstall
promptfm status
promptfm doctor
promptfm config
promptfm config show
promptfm pause
promptfm resume
promptfm history --limit 10
promptfm history --clear --yes
promptfm wrapped
promptfm wrapped --output weekly-mix.svg
promptfm open-last
promptfm replay
promptfm like
promptfm dislike
promptfm test
promptfm mcp
```

`open-last` and `replay` explicitly authorize opening the latest accepted recommendation. `like` and `dislike` set feedback on that recommendation. `test` validates configuration and generates a sample URL without opening music or recording a song. `doctor` checks local configuration, adapter state, and playback detection; it does not exercise a live host session. Non-interactive command output is JSON, pretty-printed by default; `--json` produces compact JSON. Invalid CLI arguments use clap's exit code 2; runtime errors use exit code 1.

The global `--state-dir` option isolates configuration, history, and fixture agent homes beneath a chosen directory. It is intended for tests and diagnostics; MCP registrations installed with this option pass the absolute directory to their subprocess.

### Your weekly mix

Run `promptfm wrapped` to export a 1200 × 1200 SVG album-style card from the rolling last seven days of local recommendation history. The default destination is `promptfm-wrapped.svg` in the current directory; `--output` selects another path whose parent directory already exists. The command refuses to replace an existing file. Open the SVG in a browser or an image editor to view and share it. Nothing is uploaded or opened automatically.

The JSON result and card include accepted recommendation count, unique song-and-artist pairs, tagged session count, dominant recommendation mood, top recommended artist, and the latest recommendation as the standout track. Song and artist identities fold case, whitespace, and Unicode NFC for counting. Ties for mood or artist go to the most recently recommended candidate. Tagged sessions count only distinct non-empty session identifiers supplied by the coding agent; they cannot measure every coding session. The card does not infer listening, favorite genres, or coding personality. Stored explanations and session identifier values are omitted.

An empty seven-day window returns `status: "empty"` with no output file. Configured retention is applied first, so a retention period shorter than seven days or deleted history reduces the available recap. The report includes Unix timestamps for its UTC window and an absolute output path when a card is created. Use `promptfm wrapped --json` for compact machine-readable output.

## Configuration

`promptfm config show` reports the actual configuration path. Platform directories are selected with the `directories` crate. On typical Linux systems configuration is under `$XDG_CONFIG_HOME/promptfm` (usually `~/.config/promptfm`) and history under the local data directory. Use the paths reported by `status` on every platform rather than assuming a location.

```sh
promptfm config --provider youtube-music --frequency rare --genres indie,rock
promptfm config --cooldown-minutes 30
promptfm config --policy ask-before-opening
promptfm config --policy always-open --consent-auto-open
```

Both automatic policies require explicit `--consent-auto-open`. Opening a URL may interrupt media and does not guarantee a song starts playing. Manual TOML changes to an automatic policy must also include its authorization field.

A representative default configuration is:

```toml
version = 1
enabled = true

[music]
provider = "spotify"
storefront = "us"
favorite_genres = []
preferred_languages = ["en"]
allow_explicit = true
instrumental_only = false

[recommendations]
frequency = "occasional"
cooldown_minutes = 20
minimum_user_turns = 5
prevent_duplicates = true
duplicate_window_days = 7
retention_days = 90

[playback]
policy = "suggest_only"
automatic_opening_authorized = false
respect_paused_media = true
respect_unknown_status = true

[quiet_hours]
enabled = false
start = "00:00"
end = "08:00"

[privacy]
store_reasons = false
telemetry = false
store_conversations = false

[agents]
```

Frequency presets set minimum spacing to 45, 20, and 10 minutes for `rare`, `occasional`, and `frequent`. `--cooldown-minutes` can customize it. Quiet hours use the computer's local timezone, support overnight ranges, and treat equal start and end as a full quiet day. The agent decides whether a moment merits a recommendation; the preset is not a scheduler.

Unknown fields, unsupported versions, invalid values, or malformed TOML are errors. PromptFM preserves the file instead of resetting it. Version 1 is the only supported configuration schema; no older migration is needed. Music preferences are advisory: explicit-content and instrumental status cannot be reliably verified without track metadata.

## Providers

| Provider | Link type | Verification |
|---|---|---|
| Spotify | Public search page | Search results checked |
| YouTube Music | Public search page | Search results checked |
| Apple Music | Public search page, configurable two-letter storefront | Search results checked |
| YouTube | Public search page | Search results checked |
| Deezer | Public search route | Results not verified without login |
| TIDAL | Public search route | Results not verified without login |
| Anghami | Public search page | Song and artist search results checked |

Links encode Unicode and reserved characters using the `url` crate. They are search results, not verified direct tracks. No platform authentication, exact-track lookup, playback control, private endpoint scraping, or custom URL templates are implemented. Public website routes can change independently of PromptFM.

Select Anghami with `promptfm config --provider anghami`, or `promptfm install --provider anghami` during setup. The current public search route is `https://play.anghami.com/search/{query}`. This URL pattern is not a published integration contract and may change; see [Anghami's search guidance](https://support.anghami.com/hc/en-us/articles/229187487-How-to-Search-For-Your-Favorite-Music-on-Anghami).

## Opening policies and playback

| Policy | Behavior |
|---|---|
| `suggest_only` | Return a link |
| `ask_before_opening` | Return `confirmation_required`; the user runs `promptfm open-last` |
| `open_when_idle` | Automatically open only after two stopped-state checks and local consent |
| `always_open` | Automatically open after local consent regardless of detection |

MCP calls cannot manufacture manual consent. The MCP opening tool applies local policy independently of the model's claims. Paused and unknown media always block idle-only opening. Successfully opening a link is reported as `opened`, never as verified playback.

Current platform coverage is deliberately limited:

- **Linux:** optional `playerctl --all-players status` checks compatible MPRIS players, including participating browsers. Playing and paused states are recognized. Missing tools, timeout, failure, and all-stopped results remain `unknown`, since the detector cannot establish complete system-wide idle coverage.
- **macOS:** detection currently returns `unknown`; native detection is not implemented.
- **Windows:** [Global System Media Transport Controls](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager) checks all available sessions exposed by participating applications on Windows 10 version 1809 or later. Playing and paused states are recognized. Session access errors, request timeouts, and empty or stopped-only results remain `unknown`. This API does not expose every application producing media, and permission or capability restrictions may make detection unavailable. The request wait is limited to two seconds; individual native calls remain subject to operating-system response times. Runtime behavior has not been exercised on Windows in this checkout.

Consequently, the real detector currently never authorizes idle-only automatic opening. Suggest-only, ask mode, explicit CLI opening, and opted-in always-open remain usable. This limitation is preferable to interpreting incomplete visibility as idle. Tests may inject a stopped detector to verify the policy branch, but that does not establish native platform coverage.

## Privacy and local history

History stores accepted song metadata, generated provider URL, timestamp, action, optional session identifier, and feedback. Reasons are **not stored by default** because they may reveal project information; enabling `privacy.store_reasons` makes them local history fields. Do not put secrets, code, or proprietary details in song metadata or explanations.

PromptFM does not read or upload transcripts and makes no recommendation API requests. The agent's own service and data handling are outside PromptFM's control. Opening a provider link contacts that provider through the operating system's application or browser.

SQLite serializes recommendation acceptance so concurrent agents cannot bypass the global cooldown. History expires after `recommendations.retention_days` when PromptFM processes recommendations or accesses history. Duplicate identity folds case and whitespace and uses Unicode NFC, so canonically equivalent spellings match. Existing v1/v2 history is normalized during the transactional upgrade. Separate SHA-256 fingerprints of normalized song and artist names, with their latest recommendation timestamps, are retained for `recommendations.duplicate_window_days`, even when visible history expires sooner. Duplicate checks also consult retained history if the duplicate window is increased. Fingerprints do not contain reasons, session identifiers, or other song metadata; predictable song names can still be guessed from them. `promptfm history --clear --yes` deletes both history and fingerprints while retaining cooldown state. Unix configuration/data directories use private permissions and history files use mode `0600`; Windows relies on the user's profile directory access controls. This is local storage, not encryption.

## Troubleshooting

- **Nothing appears:** wait for a meaningful milestone, check `promptfm status`, and confirm the host loaded the instructions and MCP tools. The model is not guaranteed to recommend on a schedule.
- **Agent missing:** install its executable and ensure the terminal launching PromptFM has it on `PATH`.
- **MCP fails after moving the binary:** inspect the registered absolute command. Uninstall with the originally registered binary when possible, or carefully remove only the PromptFM entry before reinstalling.
- **Conflict or malformed config:** inspect the path in the error, repair it manually, and rerun the dry-run. PromptFM does not overwrite a conflicting registration.
- **Music does not start:** a search page was opened; provider and browser behavior determine playback. PromptFM does not click results or start playback.
- **Idle mode only suggests:** current real detectors cannot positively establish idle. See platform coverage above.
- **Cooldown persists after history deletion:** this is intentional to preserve enforcement across simultaneous agents.

## Development and contribution

See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md). A stable Rust toolchain with rustfmt and Clippy is required. SQLite is bundled; platform builds need the normal C compiler/linker toolchain.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo build --locked --release
```

CI checks Linux, macOS, and Windows. A version tag builds and publishes GitHub Release archives and SHA-256 checksums for Linux x86_64/aarch64, macOS Intel/Apple Silicon, and Windows x86_64. The Linux release workflow rejects binaries that require glibc newer than 2.35.

## Roadmap

- Native playback detection with documented coverage on macOS and Windows runtime validation.
- A verified Linux idle-detection strategy and direct MPRIS integration.
- Real host-session validation for all three priority adapters and environment override support.
- Additional adapters after their current configuration and permission models are verified.
- Optional official provider APIs for exact tracks, without weakening local permissions.
- Signed release artifacts and registry publication.

PromptFM is licensed under [MIT](LICENSE).
