# CLI Reference

[English](./CLI.md) · [Русский](../RU/CLI.md)

## Commands

| Command | Purpose |
| --- | --- |
| `sbxn connect <path>` | Bind the current project to a knowledge base; validates `agent-memory/00-core.md`; never builds |
| `sbxn connect --default <path>` | Set the user default knowledge base |
| `sbxn disconnect` | Disable the knowledge base in the current project (`disabled`, not `inherit`) |
| `sbxn disconnect --default` | Clear the user default knowledge base |
| `sbxn up` | Reconcile images and the container without attaching |
| `sbxn` | Reconcile, then open an interactive shell in the sandbox |
| `sbxn <command> [args...]` | Reconcile, then run a pass-through command in the sandbox |
| `sbxn status` | Show bindings, selected agents, tool layers, images, container state, and warnings |
| `sbxn agents [list]` | List available agents and the current selection |
| `sbxn agents set <id>...` | Set the global agent profile; `sbxn agents set` clears it |
| `sbxn tools [list]` | Show base, profile, and project mise layers and their contents |
| `sbxn --help`, `sbxn --version` | Show CLI help or version |

`sbxn build` does not exist in the current contract. `sbxn up` and the default `sbxn` invocation perform reconcile; only missing or stale layers are rebuilt.

Built-in command names (`connect`, `disconnect`, `up`, `status`, `agents`, `tools`, `help`) are parsed as `sbxn` commands. Any other first argument is treated as a pass-through command inside the container.

## State directory

State, bindings, and managed layer configuration live in the OS state directory:

- Linux: `$XDG_STATE_HOME/sbxn` or `~/.local/state/sbxn`
- macOS: `~/Library/Application Support/sbxn`
- Windows: `%LOCALAPPDATA%\sbxn` (falls back to `%APPDATA%\sbxn`)

Set `SBXN_STATE_DIR` to override the location.

Typical layout:

```text
<state>/
├── config.json
├── tools/
│   ├── base.toml
│   └── profile.toml
├── build/
│   ├── base/
│   ├── agents/
│   └── project/
└── projects/
    └── <project-id>/
        └── agent-state/
```

The project ID is a stable 16-character hexadecimal hash derived from the canonical workspace path. Absolute paths and machine-local bindings are stored in the state directory, not in project repositories.

## Environment variables

| Variable | Where used | Purpose |
| --- | --- | --- |
| `SBXN_STATE_DIR` | Host CLI | Override the OS state directory |
| `SBXN_PROJECT_ID` | Container, `docker-compose.yml` | Stable project identifier exposed to the entrypoint |
| `SBXN_KB_ENABLED` | Container | `1` when the knowledge base is enabled, `0` otherwise |
| `SBXN_KB_DIR` | Container | Knowledge-base mount point, default `/opt/sbxn/kb` |
| `SBXN_AGENT_STATE` | Container | Per-project agent state root, default `/agent-state` |
| `SBXN_WORKDIR` | `docker-compose.yml` | Host workspace directory mounted by the optional Compose service |

## Container mounts

`sbxn` starts the container with:

- the project workspace mounted read-write at `/workspace`;
- the per-project agent state mounted read-write at `/agent-state`;
- the connected knowledge base, when enabled, mounted read-only at `/opt/sbxn/kb`.

On Unix, the container runs as the host UID/GID of the workspace. On all platforms the agent runs as a non-root user.

## Related pages

- [Quick Start](./QuickStart.md)
- [Knowledge Base Integration](./KnowledgeBase.md)
- [Architecture](./Architecture.md)
