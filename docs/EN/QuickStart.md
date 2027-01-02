# Quick Start

[English](./QuickStart.md) · [Русский](../RU/QuickStart.md)

## Requirements

- Rust toolchain (stable) to build `sbxn`.
- Docker CLI available in `PATH` for `sbxn up`, `sbxn down`, `sbxn`, and pass-through commands. `connect`, `disconnect`, `status`, `agents`, and `tools` work without Docker.
- A knowledge base directory is optional. For `sbxn connect`, it must contain `agent-memory/00-core.md`.

## Build

```sh
cargo build
```

The binary is written to `target/debug/sbxn`. For convenience, place it in `PATH` as `sbxn`, or run the examples below with `./target/debug/sbxn`.

## Configure a project

Select an agent in the global profile. Agents are opt-in and none are installed by default:

```sh
sbxn agents set opencode
```

Bind the current project to a knowledge base. The base is disabled until explicitly connected:

```sh
sbxn connect ../knowledge-base
```

Set a user default instead, inherited by projects without their own binding:

```sh
sbxn connect --default ../knowledge-base
```

Disable the knowledge base for the current project, or clear the default:

```sh
sbxn disconnect
sbxn disconnect --default
```

`sbxn connect` only validates and stores the binding; it never builds images.

## Run the sandbox

Reconcile images and the project container without attaching:

```sh
sbxn up
```

Reconcile, then open an interactive shell in `/workspace`:

```sh
sbxn
```

Reconcile, then run a pass-through command:

```sh
sbxn git status
```

The first run builds the base image, the selected agent image, and the project image when their fingerprints are missing or stale.

Run a separate container instance sharing the same workspace and agent state:

```sh
sbxn -i second
sbxn up -i second
```

Remove one instance or every container of the project without touching workspace files or agent state:

```sh
sbxn down -i second
sbxn down --all
```

## Next steps

- [CLI Reference](./CLI.md)
- [Knowledge Base Integration](./KnowledgeBase.md)
- [Agents](./Agents.md)
- [Troubleshooting](./Troubleshooting.md)
