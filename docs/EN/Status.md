# Status

[English](./Status.md) · [Русский](../RU/Status.md)

Checked: 2026-12-31.

## Implemented

- Rust host CLI: `connect`, `disconnect`, `up`, `status`, `agents`, `tools`, interactive shell, and pass-through commands.
- OS state directory, stable project IDs, knowledge-base resolution, and global agent profile.
- Read-only knowledge-base deployment with automatic adapter generation and cleanup; OpenCode module.
- mise delegation: base, profile, and project layers with `mise install`, `mise bootstrap packages apply`, and managed binary symlinks.
- Fingerprint-driven image chain: base -> selected agents -> project environment.
- Per-project agent state isolation, non-root execution, and host UID/GID mapping on Unix.
- Bilingual documentation in `docs/EN/` and `docs/RU/`.

## In progress

- Connecting external files outside the knowledge base and project directory is not implemented yet and is in progress.

## Planned

- Interactive tool manager and auto-detection workflow.
- Optional normalized history archive.
- Richer diagnostics and degraded-state reporting when bootstrap packages are removed.
- Additional agent modules after explicit user requests.

## Related pages

- [Agents](./Agents.md)
- [Architecture](./Architecture.md)
- [Development Guide](./Development.md)
