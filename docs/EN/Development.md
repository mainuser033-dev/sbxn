# Development Guide

[English](./Development.md) · [Русский](../RU/Development.md)

## Requirements

- Stable Rust toolchain.
- Docker CLI in `PATH` for end-to-end reconciliation checks.
- `bash` for syntax checks of container scripts and for container runtime helpers.

## Repository layout

```text
build.rs                  generates the agent registry from agents/*/agent.toml
src/
├── main.rs               CLI parsing, command dispatch, status output
├── config.rs             state config, bindings, locked atomic updates
├── paths.rs              state directory, stable project IDs, file locks
├── environment/          tool model, parsing, resolver, edits, state, stateless detection, temp build contexts
├── tools/                `sbxn tools` CLI handlers and interactive manager
├── docker.rs             Docker CLI wrapper, state probing, build/container commands
├── reconcile.rs          instance-aware image/container reconciliation, down, and exec
├── error.rs              error type
└── agents/               agent module trait and generated registry
agents/<id>/              self-contained agent modules
assets/                   entrypoint and mise link helper embedded into images
tests/                    CLI integration tests
docs/EN/, docs/RU/        mirrored documentation
docs/images/              shared diagrams
Dockerfile, entrypoint.sh standalone image and project-state entrypoint
docker-compose.yml        optional local service definition
```

## Build and test

```sh
cargo build
cargo test
./target/debug/sbxn agents list
```

For an isolated manual check without touching the user state directory:

```sh
SBXN_STATE_DIR=/tmp/sbxn-dev ./target/debug/sbxn status
```

Shell scripts that run inside the container can be checked with:

```sh
bash -n entrypoint.sh
bash -n assets/entrypoint.sh
bash -n assets/link-mise-tools.sh
bash -n agents/opencode/deploy.sh
bash -n agents/claude/deploy.sh
bash -n agents/codex/deploy.sh
bash -n agents/antigravity/deploy.sh
```

Docker reconciliation requires a working Docker CLI and Engine; unit and CLI tests do not require Docker (Docker tests use fake CLI scripts in temporary `PATH` directories). The test suite covers instance creation, reuse/start/recreate behavior, `down` targeting, read-only state guarantees, stale config compatibility, locked config updates, build-context cleanup, and warnings for malformed detection files. A real Docker Engine control run remains a manual release check.

## Documentation rules

- Keep English and Russian pages mirrored under `docs/EN/` and `docs/RU/`.
- Keep one topic per page and link related pages with relative links.
- Place shared diagrams in `docs/images/`.
- Update both language versions when behavior, CLI flags, or paths change.
- Keep the root `README.md` concise; put details in `docs/`.
- Do not include credentials, tokens, or personal environment paths in examples.

## Change checklist

1. Keep the host CLI free of Bash/PowerShell runtime dependencies; shell scripts stay inside the Linux container.
2. Do not add provider credentials or secrets to manifests, scripts, images, or tests.
3. Keep knowledge-base integration read-only and adapter cleanup idempotent.
4. Keep `status`, `agents list`, and `tools list` read-only: no state writes, no workspace writes, and no prompts.
5. Keep persistent state minimal; store container instances in Docker labels and build contexts in the OS temporary directory, not under the state directory.
6. Add or update tests for behavior changes.
7. Update both documentation languages and `docs/EN/Status.md` / `docs/RU/Status.md` when scope changes.
8. Use concise English imperative commit subjects, one logical change per commit, and do not end commit messages with a period.

## Related pages

- [Adding an Agent Module](./AddingAnAgent.md)
- [Contributing](./Contributing.md)
- [Architecture](./Architecture.md)
