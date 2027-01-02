# sbxn

[![CI](https://github.com/mainuser033-dev/sbxn/actions/workflows/ci.yml/badge.svg)](https://github.com/mainuser033-dev/sbxn/actions/workflows/ci.yml)

`sbxn` manages isolated Docker-based development sandboxes for coding agents on Arch Linux, Windows 11, and macOS. The host CLI is a Rust binary; the runtime contract is the Docker CLI only, and no Docker Compose or host shell is required.

## Core guarantees

- **Host isolation.** The host stays clean: projects are mounted into containers, while configuration, tool layers, and per-project agent state live in the OS state directory; build contexts use the OS temporary directory.
- **Opt-in agents.** Agent modules are independent directories and none are installed by default; select them in a global profile with `sbxn agents set <id>`.
- **Read-only knowledge base.** An external knowledge base is bind-mounted read-only; `sbxn connect <path>` enables it and derived adapter files are deployed automatically at container start.
- **Reproducible tooling.** mise manages base, profile, and project tool layers, and fingerprints drive incremental image builds.
- **Disposable instances.** One project can run several independent containers with `-i <name>` sharing the same workspace and agent state; `sbxn down` removes only containers, and `sbxn up`/`sbxn` reconcile the selected instance.

## Quick start

```sh
cargo build
./target/debug/sbxn agents set opencode
./target/debug/sbxn connect ../knowledge-base
./target/debug/sbxn up
./target/debug/sbxn
```

Rust toolchain (stable) is required to build. Docker CLI in `PATH` is required for `up`, `down`, `sbxn`, and pass-through commands; `connect`, `disconnect`, `status`, `agents`, and `tools` work without Docker.

## Documentation

- [Documentation (English)](docs/README.md)
- [Документация (русский)](docs/RU/README.md)

## Security

Please report vulnerabilities privately according to the [Security Policy](SECURITY.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
