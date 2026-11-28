# Security policy

PromptFM 0.1 is an unreleased MVP. No long-term support policy or security response deadline is established yet.

## Reporting a vulnerability

Do not post credentials, transcripts, private code, or exploit details in a public issue. If the repository provides GitHub private vulnerability reporting, use its Security tab to submit a private report. Otherwise ask the maintainer for a private reporting channel before sharing details; no security mailbox is published yet.

Include the affected version, operating system, reproduction steps using synthetic data, expected permission boundary, and observed behavior. Avoid attaching real configuration or history files unless they have been carefully redacted.

## Security boundaries

Agent-supplied metadata is untrusted. PromptFM validates lengths and control characters, builds links to fixed provider destinations, and does not expose arbitrary commands, files, or URLs through MCP. Automatic opening depends on local configuration; an agent's assertion of consent is insufficient. Explicit `open-last` and `replay` commands authorize opening the latest accepted song.

Local history is not encrypted. Reasons are omitted by default, but song metadata and session identifiers can still disclose information if sensitive text is submitted. Unix storage uses restrictive permissions; Windows storage relies on the user's profile ACL. Other processes running as the same user can modify local configuration and history. PromptFM is not a sandbox against them.

Playback detection is incomplete. Unknown and paused media block idle-only opening. Current native detectors never establish confirmed idle. Always-open is an explicitly authorized policy that can interrupt media. A successful URL-open operation does not prove playback.

Configuration writes are atomic per file where supported; updating multiple agent files is not a cross-process transaction. Back up important agent configuration before changing integrations. No tool should grant host trust or broad agent permissions on the user's behalf.

Dependency updates, real host integration checks, and platform coverage are ongoing work. Do not interpret fixture tests or planned CI jobs as proof that every external host and provider works.
