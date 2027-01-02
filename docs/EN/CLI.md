# CLI Reference

[English](./CLI.md) · [Русский](../RU/CLI.md)

## Commands

| Command | Purpose |
| --- | --- |
| `sbxn connect <path>` | Bind the current project to a knowledge base; validates `agent-memory/00-core.md`; never builds |
| `sbxn connect --default <path>` | Set the user default knowledge base |
| `sbxn disconnect` | Disable the knowledge base in the current project (`disabled`, not `inherit`) |
| `sbxn disconnect --default` | Clear the user default knowledge base |
| `sbxn up [-i <name>]` | Reconcile images and the selected container instance without attaching |
| `sbxn down [-i <name>]` | Remove the selected container instance; workspace and agent state are untouched |
| `sbxn down --all` | Remove every container of the current project; workspace and agent state are untouched |
| `sbxn [-i <name>]` | Reconcile, then open an interactive shell in the sandbox instance |
| `sbxn [-i <name>] <command> [args...]` | Reconcile, then run a pass-through command in the sandbox instance |
| `sbxn status` | Show bindings, agents, layers, effective tools/packages, suggestions, Docker state, all project containers, and warnings |
| `sbxn agents [list]` | List available agents and the current selection |
| `sbxn agents set <id>...` | Set the global agent profile; `sbxn agents set` clears it |
| `sbxn tools [list]` | Show effective tools and packages with their sources |
| `sbxn tools edit` | Open the interactive tool manager |
| `sbxn tools add <spec>...` | Add or update tools/packages, or accept detected suggestions |
| `sbxn tools remove <spec>...` | Remove a declaration after confirmation |
| `sbxn tools move <spec>... --to <layer>` | Move a declaration, with confirmation when a shared layer is involved |
| `sbxn --help`, `sbxn --version` | Show CLI help or version |

`sbxn build` does not exist in the current contract. `sbxn up` and the default `sbxn` invocation perform reconcile; only missing or stale layers are rebuilt. Reconcile prints stage progress and streams live Docker build output.

Built-in command names (`connect`, `disconnect`, `up`, `down`, `status`, `agents`, `tools`, `help`) are parsed as `sbxn` commands. Any other first argument is treated as a pass-through command inside the container.

## Container instances

`-i <name>` / `--instance <name>` selects a container instance; `SBXN_INSTANCE` provides the fallback, and the default instance is `default`. Instance options may appear before a subcommand, before a pass-through command, or after the subcommand. Names must match `[a-z0-9][a-z0-9_-]{0,31}`; an invalid name fails before Docker or state changes.

The default instance uses the container name `sbxn-<project-id>`. Other instances use `sbxn-<project-id>-<instance>`. Containers carry `sbxn.project`, `sbxn.instance`, and `sbxn.signature` labels, and `--restart unless-stopped` lets running instances return after a Docker Engine restart. All instances of a project share the same workspace mount at `/workspace` and the same agent state at `/agent-state`; there is no per-instance state on the host.

`up` and `sbxn` reconcile only the selected instance: a running container with a matching signature is reused, a stopped container is started, a missing container is created, and a stale container is removed and recreated. Other instances are never modified. `down` removes only the selected instance container, and `down --all` removes all containers with the project label; neither deletes images, workspace files, or agent state. `status` lists every container of the project by its label.

Reconcile does not retry a failed `docker exec` automatically; the process returns the command exit code. The next invocation continues with the same workspace and agent state.

## Tool layers and resolution

Editable storage layers are `base.toml` and `profile.toml` under `<state>/tools/`. Project files are `mise.toml` and `.tool-versions` in the project root. The effective environment is resolved with the priority `base.toml < profile.toml < .tool-versions < mise.toml`; packages are read only from the TOML layers. `sbxn status` and `sbxn tools` use the same resolver and print each effective item with its source, for example `node 22.0.0 — .tool-versions`.

Edits preserve comments and formatting. Removing the last entry from `[tools]`, `[bootstrap.packages]`, or the parent `[bootstrap]` table removes the empty table unless it contains comments. Removing from `.tool-versions` preserves comments and line endings and deletes all matching declaration lines. New project declarations are always written to `mise.toml`, never to `.tool-versions`.

## Tool commands

### `sbxn tools [list]`

Lists effective tools and packages with source labels, followed by pending auto-detection suggestions when present. Unreadable or malformed detection sources produce warnings and do not fail the command. The command is read-only and never creates or changes state files.

### `sbxn tools edit`

Opens the numbered terminal manager (not a full-screen TUI). It shows the effective environment and pending suggestions, and supports adding tools/packages, removing an exact declaration, moving an exact declaration, reviewing suggestions, and listing all declarations. The manager requires a TTY; `0` returns to the previous menu or quits, and EOF exits without changing files.

### `sbxn tools add <spec>... [--layer base|profile|project] [--package] [--detected [name...|all]]`

- Adds or updates tools by default in the project layer (`mise.toml`). `--layer` selects `base`, `profile`, or `project`.
- `--package` treats specifications as bootstrap packages (`[bootstrap.packages]`).
- Adds do not ask for confirmation.
- `--detected` accepts pending auto-detection suggestions instead of specifications. Names select suggestions by tool name; an empty list or `all` accepts all pending suggestions. The target defaults to the project layer; `base` is rejected because suggestions are written only to `mise.toml` or `profile.toml`. `--detected` conflicts with `--package`.

### `sbxn tools remove <spec>... [--layer base|profile|project|tool-versions] [--package] [--noconfirm]`

Removes a declaration. Without `--layer`, it removes the effective declaration (highest-priority layer). `--layer` limits removal to `base`, `profile`, `project` (`mise.toml`, falling back to `.tool-versions`), or `tool-versions` specifically. `--package` selects `[bootstrap.packages]`.

Every removal asks for confirmation. Removing packages prints a warning that the sandbox may degrade. `--noconfirm` skips confirmation. Without a TTY and without `--noconfirm`, the command fails before changing files.

### `sbxn tools move <spec>... --to base|profile|project [--from base|profile|project|tool-versions] [--package] [--noconfirm]`

Moves a declaration between layers. `--to` is required. Without `--from`, the effective declaration is the source. `--from` accepts `base`, `profile`, `project`, or `tool-versions`. Moving to or from a shared layer (`base` or `profile`) requires confirmation and prints a warning that the change affects every project using that layer. `--noconfirm` skips confirmation; without a TTY and without `--noconfirm`, the command fails before changing files. Multi-file moves stage temporary files in the target directories and roll back already replaced files if a later replacement fails.

## Auto-detection

Version-file detection is always enabled and cannot be disabled:

- `.python-version` suggests `python` with the pinned version;
- `.nvmrc` or `.node-version` suggests `node`;
- `rust-toolchain.toml` suggests `rust` from `[toolchain].channel`.

Manifest heuristics are always enabled:

- `package.json` suggests `node latest`;
- `pyproject.toml` or `requirements.txt` suggests `python latest` (the first existing file wins);
- `Cargo.toml` suggests `rust latest`;
- `go.mod` suggests `go` with the `go` directive version, or `latest`.

Version-file suggestions take priority over manifest suggestions for the same tool. Duplicates are never produced, already declared tools are skipped, and `.tool-versions` is an explicit layer rather than a suggestion source. Suggestions never install anything automatically.

Suggestions are recomputed on every scan as a pure function of workspace files and the effective environment. No decisions file, manifest-detection setting, or interactive prompt exists: an accepted suggestion disappears once the tool is declared in `mise.toml` or `profile.toml`, and a rejected suggestion simply reappears on the next scan while its source remains. Unreadable or malformed individual files are reported as warnings while other sources continue. Detection never writes state or project files.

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
├── run/locks/                  # transient empty lock files
└── projects/
    └── <project-id>/
        └── agent-state/
```

Each image build materializes a unique temporary context under `<system-temp>/sbxn/contexts/` and removes it on success, error, panic, or normal process exit; the next reconcile also removes abandoned contexts and old leftover directories. Per-tag and per-container locks live under `<state>/run/locks/` and serialize concurrent builds and instance lifecycle operations. `config.json` stores only schema version, bindings, and the global agent profile.

`status`, `agents list`, and `tools list` are strictly read-only: they do not create or change files in the state directory, do not write to the workspace, and never prompt. Mutating commands update `config.json` through a lock with a unique temporary file and atomic rename; no fixed `config.json.tmp` exists.

The project ID is a stable 16-character hexadecimal hash derived from the canonical workspace path. Absolute paths and machine-local bindings are stored in the state directory, not in project repositories.

## Environment variables

| Variable | Where used | Purpose |
| --- | --- | --- |
| `SBXN_STATE_DIR` | Host CLI | Override the OS state directory |
| `SBXN_INSTANCE` | Host CLI | Default container instance name when `-i`/`--instance` is not given |
| `SBXN_PROJECT_ID` | Container, `docker-compose.yml` | Stable project identifier exposed to the entrypoint |
| `SBXN_KB_ENABLED` | Container | `1` when the knowledge base is enabled, `0` otherwise |
| `SBXN_KB_DIR` | Container | Knowledge-base mount point, default `/opt/sbxn/kb` |
| `SBXN_AGENT_STATE` | Container | Per-project agent state root, default `/agent-state` |
| `SBXN_WORKDIR` | `docker-compose.yml` | Host workspace directory mounted by the optional Compose service |

## Container mounts

`sbxn` starts each instance container with:

- the project workspace mounted read-write at `/workspace`, shared by all instances of the project;
- the per-project agent state mounted read-write at `/agent-state`, shared by all instances of the project;
- the connected knowledge base, when enabled, mounted read-only at `/opt/sbxn/kb`.

On Unix, the container runs as the host UID/GID of the workspace. On all platforms the agent runs as a non-root user.

## Related pages

- [Quick Start](./QuickStart.md)
- [Knowledge Base Integration](./KnowledgeBase.md)
- [Architecture](./Architecture.md)
