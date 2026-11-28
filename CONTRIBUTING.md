# Contributing to PromptFM

PromptFM is an early Rust MVP. Keep changes focused and document observable behavior and limitations. No contribution should add a second model, a backend, conversation collection, telemetry, or implicit permission to open music.

## Local development

Install the stable Rust toolchain, rustfmt, Clippy, and your platform's C compiler/linker. SQLite is bundled. Clone the source, then run:

```sh
cargo build --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
```

Run `cargo run -- --help` to inspect CLI options. To exercise configuration without changing your real agent home, provide a new absolute directory using `--state-dir`. Do not use real conversation data, credentials, or browser opening in tests. The override is for local diagnostics and fixtures; installed MCP entries do not propagate it.

## Changes and tests

Follow the existing single-package architecture. Use dependency injection for the clock, playback detector, opener, and directories. Scenario tests should cover authorization boundaries, preservation of unrelated configuration, failure handling, and concurrent access rather than only struct construction.

Before adding an adapter, verify its current official MCP schema, instructions, trust model, environment overrides, and platform paths. Add fixture-based install/reinstall/uninstall tests, and label live integrations unverified until exercised. Never enable broad host permissions.

Provider changes must use safe URL construction and fixed destinations. Native playback changes must distinguish incomplete visibility from confirmed idle. Keep stdout clean in MCP mode. Do not log recommendation reasons or secrets.

Use short imperative commit subjects, keep each change coherent, and explain which checks ran. Do not claim Windows/macOS validation from a Linux-only build. Open security reports using the process in SECURITY.md rather than a public issue containing exploit details or user data.

## Releases

The tag workflow only builds downloadable workflow artifacts and checksums. Maintainer authorization is required before any external release or package publication. Review license ownership, package metadata, supported platform claims, signatures, and install instructions before a first public release.
