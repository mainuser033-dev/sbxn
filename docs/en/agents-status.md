# Agent Implementation Status

Checked: 2026-12-30. This file tracks the status of agent modules, similar to `prompt-recommendations/STATUS.md`.

| Agent | Priority | Status | Gaps |
| --- | --- | --- | --- |
| OpenCode | 1 | `partial` | Official CLI install fragment and read-only knowledge-base deployment (verbatim core in `AGENTS.md`, flat skill symlinks) are implemented. Session continuity relies on persistent per-project state under `/agent-state`; explicit host transcript import and extra provider adapters are not implemented. The CLI version is not pinned by the module. |
| Claude | 2 | `planned` | Added only on explicit user request. |
| Codex | 3 | `planned` | Added only on explicit user request; official recommendations are not collected yet. |
| Antigravity | 4 | `planned` | Added only on explicit user request; official recommendations and CLI capabilities are not collected yet. |

## Core support status

Implemented:

- Rust host CLI; global agent profile (`sbxn agents`); `connect` / `disconnect` / `up` / `status`.
- Layer fingerprints and image chain: base -> selected agents -> project environment.
- mise delegation: base/profile/project configs, `mise install`, `mise bootstrap packages apply`, `mise bin-paths` symlinks into `/usr/local/bin`.
- Project state isolation and non-root execution with host UID/GID mapping on Unix.
- OpenCode knowledge-base deployment at container start, with cleanup when the knowledge base is disabled.

Planned:

- Interactive tool manager and auto-detection workflow.
- Optional normalized history archive.
- Richer diagnostics and degraded-state reporting when bootstrap packages are removed.
- Additional agents after explicit user commands.
