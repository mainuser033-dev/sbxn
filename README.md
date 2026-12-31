# sbxn

`sbxn` manages isolated Docker-based development sandboxes for coding agents on Arch Linux, Windows 11, and macOS. It keeps the host clean: the host CLI is a Rust binary, the runtime contract is the Docker CLI only, and no Docker Compose or host shell is required.

## What it does

- Binds a project (or a user default) to a read-only `knowledge-base` mount: `sbxn connect <path>`, `sbxn disconnect`.
- Selects agents in a global user profile: `sbxn agents set opencode`; agents are opt-in and none are installed by default.
- Provisions tools through [mise](https://mise.jdx.dev/) layers: base system config in the base image, global user profile config, and the project's `mise.toml` / `mise.lock` / `.tool-versions`. `sbxn` does not implement its own version resolver.
- Reconciles images and the project container through one lifecycle: `sbxn up` reconciles without attaching; `sbxn` reconciles, opens a shell, and `sbxn <command>` runs a pass-through command.
- Keeps agent state isolated per project under the user state directory, mapping the host UID/GID on Unix and running the agent as a non-root user.

## Requirements

- Rust toolchain to build `sbxn` (stable).
- Docker CLI available in `PATH` for `up`, `sbxn`, and pass-through commands. `connect`, `disconnect`, `status`, `agents`, and `tools` work without Docker.

## Build and test

```sh
cargo build
cargo test
```

## Commands

| Command | Purpose |
| --- | --- |
| `sbxn connect <path>` | Bind the current project to a knowledge base; validates `agent-memory/00-core.md`; never builds |
| `sbxn connect --default <path>` | Set the user default knowledge base |
| `sbxn disconnect` | Disable the knowledge base in the current project (`disabled`, not `inherit`) |
| `sbxn disconnect --default` | Clear the user default knowledge base |
| `sbxn up` | Compute fingerprints, build stale layers, create or start the container |
| `sbxn` | Reconcile, then open an interactive shell in the sandbox |
| `sbxn <command> [args...]` | Reconcile, then run a command in the sandbox |
| `sbxn status` | Show bindings, selected agents, tool layers, images, container state, warnings |
| `sbxn agents [list]` | List available agents and the current selection |
| `sbxn agents set <id>...` | Set the global agent profile; `sbxn agents set` clears it |
| `sbxn tools [list]` | Show base, profile, and project mise layers and their contents |

State, bindings, and managed layer configs live in the OS state directory (`$XDG_STATE_HOME/sbxn` or `~/.local/state/sbxn` on Linux, `~/Library/Application Support/sbxn` on macOS, `%LOCALAPPDATA%\sbxn` on Windows). Set `SBXN_STATE_DIR` to override.

## Current status

The core host CLI, state/binding resolution, mise-based layer generation, fingerprint-driven image builds, OpenCode module, and read-only knowledge-base deployment are implemented. The interactive tool manager, auto-detection workflow, optional normalized history archive, and diagnostics beyond `status` warnings are not implemented yet. See [agent status](docs/en/agents-status.md) and [architecture decisions](docs/en/architecture-decisions.md).

## Documentation

- [Architecture decisions (English)](docs/en/architecture-decisions.md) · [Архитектурные решения (русский)](docs/ru/architecture-decisions.md)
- [Agent status (English)](docs/en/agents-status.md) · [Статус агентов (русский)](docs/ru/agents-status.md)
- [Adding an agent (English)](docs/en/adding-an-agent.md) · [Добавление агента (русский)](docs/ru/adding-an-agent.md)

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
