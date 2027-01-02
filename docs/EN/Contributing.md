# Contributing

[English](./Contributing.md) · [Русский](../RU/Contributing.md)

## Issues

Before opening an issue:

1. Check the documentation, starting from [docs/README.md](../README.md).
2. Make sure a similar issue is not already open.
3. Provide the operating system, `sbxn` version, steps to reproduce, expected and actual behavior, and relevant command output.

Run `sbxn status` and include the output when useful. Review the output and logs before posting: remove credentials, tokens, personal paths, and any secret values. Never paste secrets into issues or pull requests.

## Pull requests

Keep each pull request focused on one problem:

1. Preserve the project boundaries: `knowledge-base` stays external and read-only; `sbxn` owns integration code and agent state.
2. Do not add credentials or secrets to manifests, scripts, images, tests, or documentation examples.
3. Keep agent modules independent and opt-in; do not install agents by default.
4. Make container scripts idempotent and safe when the knowledge base is disabled.
5. Add or update tests for behavior changes.
6. Update both English and Russian documentation under `docs/EN/` and `docs/RU/`.
7. Update [Status](./Status.md) and [Status (Russian)](../RU/Status.md) when implementation scope changes.

## Checks

```sh
cargo build
cargo test
bash -n entrypoint.sh
bash -n assets/entrypoint.sh
bash -n assets/link-mise-tools.sh
bash -n agents/opencode/deploy.sh
bash -n agents/claude/deploy.sh
bash -n agents/codex/deploy.sh
bash -n agents/antigravity/deploy.sh
```

Docker-based manual checks are recommended when changing reconciliation, image generation, or container mounts.

## Commits

- Use concise English imperative subjects.
- Keep one logical change per commit and include only related files.
- Do not end commit messages with a period.

## Adding an agent

Follow [Adding an Agent Module](./AddingAnAgent.md).

## Related pages

- [Development Guide](./Development.md)
- [Architecture](./Architecture.md)
- [Troubleshooting](./Troubleshooting.md)
