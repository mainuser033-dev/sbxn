# Status

[English](./Status.md) · [Русский](../RU/Status.md)

Checked: 2027-01-02.

## Implemented

- Rust host CLI: `connect`, `disconnect`, `up`, `down`, `status`, `agents`, `tools`, interactive shell, and pass-through commands. Reconcile prints stage progress and streams live Docker build output.
- Multiple container instances per project: `-i`/`--instance` and `SBXN_INSTANCE`, validated names, deterministic container names with `sbxn.project`/`sbxn.instance`/`sbxn.signature` labels, `sbxn down [-i NAME]` and `sbxn down --all`, and `--restart unless-stopped`. Instances share the workspace and per-project agent state; removing or recreating one instance never touches the others or host state.
- Idempotent per-instance reconciliation: running matching containers are reused, stopped containers are started, missing containers are created, and stale containers are recreated. Per-container and per-tag locks serialize lifecycle and build operations. `docker exec` failures are not retried automatically.
- Read-only guarantee for `sbxn status`, `sbxn agents list`, and `sbxn tools list`: they do not create or change state files or project files and never prompt.
- OS state directory with minimal persistent data, stable project IDs, knowledge-base resolution, and global agent profile. Config updates use a lock and unique temporary file plus atomic rename.
- Read-only knowledge-base deployment with automatic adapter generation and cleanup; OpenCode, Claude Code, Codex, and Antigravity modules (see [Agents](./Agents.md) for per-module gaps).
- Tool layers: `base.toml`, `profile.toml`, project `mise.toml`, and `.tool-versions`, resolved in that priority order by a shared resolver used by `sbxn tools` and `sbxn status`. Effective tools and packages are shown with their source.
- Tool management: `sbxn tools`, `tools list`, `tools edit`, `tools add`, `tools remove`, and `tools move`. Edits preserve comments and formatting, multi-file moves roll back on failure, and remove/move confirmations support `--noconfirm` and fail safely without a TTY.
- Numbered terminal tool manager for adding, removing, moving, reviewing suggestions, and listing declarations.
- Stateless auto-detection: version-file and manifest rules are always enabled; suggestions are recomputed from workspace files and the effective environment with no decisions file, setting, or prompt. Malformed individual sources produce warnings while other suggestions continue.
- mise delegation during image builds: base, profile, and project layers with `mise install`, `mise bootstrap packages apply`, and managed binary symlinks.
- Fingerprint-driven image chain: base -> selected agents -> project environment, with unique RAII build contexts in the OS temporary directory, abandoned-context cleanup, and per-tag locks under `<state>/run/locks/`.
- Honest Docker diagnostics in `status`: distinguishes missing CLI, unavailable Engine, and ready Engine; prints actionable hints when unavailable and reports image and all project container states as `unknown` instead of `not built` or a false container state.
- Per-project agent state isolation, non-root execution, and host UID/GID mapping on Unix.
- Bilingual documentation in `docs/EN/` and `docs/RU/`.

## In progress

- Connecting external files outside the knowledge base and project directory.

## Planned

- Optional normalized history archive.
- Richer diagnostics and degraded-state reporting (for example `sbxn doctor`) when bootstrap packages are removed.
- Additional agent modules after explicit user requests.
- Control run with a real Docker Engine on Linux and Windows: `status` with Engine off and on, two instances in one directory, removal/recreation, Docker Engine restart, image update, two parallel `sbxn up` runs, and container start. Automated tests cover these flows with a fake Docker CLI; a real Engine was not available in the implementation environment.

## Related pages

- [Agents](./Agents.md)
- [Architecture](./Architecture.md)
- [Development Guide](./Development.md)
