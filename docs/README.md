[English](./README.md) · [Русский](./RU/README.md)

# sbxn

`sbxn` manages isolated Docker-based development sandboxes for coding agents on Arch Linux, Windows 11, and macOS. It keeps the host clean: the host CLI is a Rust binary, the runtime contract is the Docker CLI only, and no Docker Compose or host shell is required.

![sbxn architecture](./images/architecture.svg)

## Core guarantees

- **Host isolation.** Project files are bind-mounted into containers; bindings, tool layers, and per-project agent state live in the OS state directory, never in the project repository; build contexts use the OS temporary directory.
- **Modular opt-in agents.** Agents are self-contained modules under `agents/<id>/`, registered at build time. None are installed by default; only the selected agents are assembled into the sandbox.
- **Read-only knowledge base.** The knowledge base is an external project mounted read-only. When connected, derived adapter files are generated automatically at container start and removed cleanly when disabled.
- **Reproducible tooling.** Tool provisioning is delegated to mise through base, user profile, and project layers. Fingerprints rebuild only stale images in the `base -> agents -> project` chain.
- **Disposable instances.** A project can run several containers with `-i <name>` sharing the workspace and agent state. `sbxn up` and `sbxn` reconcile only the selected instance; `sbxn down` removes only containers (one instance or `--all`), never project files or agent state.
- **Cross-platform host.** The host CLI is Rust on Arch Linux, Windows 11, and macOS; shell scripts stay inside the Linux container.

## Lifecycle

```sh
sbxn agents set opencode
sbxn connect ../knowledge-base
sbxn up
sbxn
```

![sbxn lifecycle](./images/lifecycle.svg)

## Navigation

- **Start**
  - [Quick Start](./EN/QuickStart.md)
  - [CLI Reference](./EN/CLI.md)
- **Core concepts**
  - [Knowledge Base Integration](./EN/KnowledgeBase.md)
  - [Agents](./EN/Agents.md)
  - [Architecture](./EN/Architecture.md)
- **Project status**
  - [Status](./EN/Status.md)
- **Development**
  - [Adding an Agent Module](./EN/AddingAnAgent.md)
  - [Development Guide](./EN/Development.md)
  - [Troubleshooting](./EN/Troubleshooting.md)
  - [Contributing](./EN/Contributing.md)

## License

Licensed under either of [Apache License, Version 2.0](../LICENSE-APACHE) or [MIT license](../LICENSE-MIT) at your option.
