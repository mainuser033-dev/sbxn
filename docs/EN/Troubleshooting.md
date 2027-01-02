# Troubleshooting

[English](./Troubleshooting.md) · [Русский](../RU/Troubleshooting.md)

Start diagnostics with:

```sh
sbxn status
```

`status` shows bindings, project ID, selected agents, layer paths, effective tools and packages with sources, pending suggestion count, Docker state, image fingerprints, all project containers and their instances, and warnings. It is read-only and works without Docker; when the CLI or Engine is unavailable, image and container state is reported as `unknown`.

## Docker CLI is missing

Error:

```text
Docker CLI is unavailable — install Docker and retry
```

Install Docker CLI and make sure `docker info` runs in the same shell. Only `up`, `down`, `sbxn`, and pass-through commands invoke Docker; `connect`, `disconnect`, `status`, `agents`, and `tools` work without it. An unavailable Docker CLI or Engine fails before state or container changes.

## Docker Engine is unavailable

`status` prints:

```text
docker: Docker Engine is unavailable — start Docker Desktop and retry: <detail>
```

and reports images and all project containers as `unknown`. Local warnings about the knowledge base and layers are still shown. Start the Docker Engine or Docker Desktop, wait until `docker info` succeeds, and run the command again. `sbxn up`, `sbxn down`, and container commands fail with the same actionable message instead of claiming images are missing or a container is stopped, and they do not alter state.

## Knowledge base rejected by connect

Error example:

```text
... does not look like a knowledge base: missing .../agent-memory/00-core.md
```

Check that the path points to the knowledge-base repository root, not to `agent-memory/` itself or another directory. `sbxn connect` validates the directory and stores its canonical path.

## Bound knowledge base disappeared

Error:

```text
bound knowledge base does not exist: <path>
```

The path stored in the binding is no longer available. Restore the directory, bind a new path with `sbxn connect <path>`, or disable the binding with `sbxn disconnect`.

## Container exits immediately

`sbxn up` prints the last container logs when a new container exits immediately. Common causes are a failed agent deployment script or an invalid knowledge-base mount. Check the output for `sbxn: warning:` or `sbxn: knowledge base is enabled but ... is missing` messages, then fix the path or script and run `sbxn up` again.

## Build fails

Reconcile prints stage progress and streams live Docker build output by default. A failed build reports the Docker exit status; inspect the preceding build output for the failing step. Build contexts live in the OS temporary directory under `sbxn/contexts/` and are removed on success, error, or panic. If a build is killed, the next reconcile removes abandoned contexts immediately via their ownership lock (and removes old lockless leftovers), then creates a fresh unique context; temporary build directories are not shared between parallel runs.

## Skills are skipped

Agent deployment skips a skill when a conflicting path or non-managed symlink already exists:

```text
sbxn: skipping skill <name>: conflicting path at <path>
```

The adapter never overwrites unknown user files or symlinks. Remove or rename the conflicting entry in the project's agent state, then restart the container or run `sbxn up` to recreate it if needed.

## Changes do not trigger a rebuild

Reconcile rebuilds only images whose fingerprints changed. Check `sbxn status` for layer paths, effective items, and image fingerprints. Typical reasons for no rebuild:

- project tool files are not named `mise.toml`, `mise.lock`, or `.tool-versions` in the project root;
- auto-detection suggestions were not accepted, so no project file changed;
- the edited file belongs to a different project;
- the container signature did not change.

Edit the relevant layer with `sbxn tools add/remove/move` or edit the project files directly, then run `sbxn up`. Base, agent, and project layers rebuild in order only when their own inputs change. `.tool-versions` participates in resolution below `mise.toml`; new declarations and accepted suggestions are written only to `mise.toml` or `profile.toml`.

## Empty base layer warning

Warning:

```text
base layer is empty; the sandbox may be missing bootstrap packages
```

The base mise layer in `<state>/tools/base.toml` has no tools or `[bootstrap.packages]`. Inspect the effective environment with `sbxn tools`; restore missing entries with `sbxn tools add <spec> --layer base`, or recreate the default file if it was unintentionally emptied. Then run `sbxn up`.

## Container instances and `down`

`sbxn status` lists every container of the project with its instance name. Use `sbxn -i <name>` / `sbxn up -i <name>` for a separate instance, or set `SBXN_INSTANCE`. Instance names must match `[a-z0-9][a-z0-9_-]{0,31}`. `sbxn down -i <name>` removes only that container and `sbxn down --all` removes all containers of the project; both keep images, workspace files, and `<state>/projects/<project-id>/agent-state`. Containers use `--restart unless-stopped`, so running instances return after a Docker Engine restart; a subsequent `up` starts stopped or recreates missing instances. All instances mount the same workspace and agent state, so do not expect `sbxn` to merge concurrent writes from multiple agents.

## Auto-detection suggestions

Version-file detection (`.python-version`, `.nvmrc`, `.node-version`, `rust-toolchain.toml`) and manifest suggestions (`package.json`, `pyproject.toml`, `requirements.txt`, `Cargo.toml`, `go.mod`) are always enabled. Suggestions are recomputed from workspace files and the effective environment on every scan; there is no setting, decisions file, or prompt. An accepted suggestion disappears once the tool is declared in `mise.toml` or `profile.toml`; an unaccepted suggestion reappears while its source exists. A malformed or unreadable detection file prints a warning and does not fail commands or suppress other suggestions.

## Agent cannot be selected

Errors:

```text
agent '<id>' is planned and cannot be selected yet
unknown agent '<id>'
```

Run `sbxn agents list`. Only `implemented` and `partial` agents can be selected; planned modules are listed for tracking only.

## State version mismatch

Error example:

```text
unsupported sbxn state version <N> in <path>/config.json
```

The state directory was written by an incompatible version. Inspect `<state>/config.json`, back it up, and use a state directory matching the running `sbxn` binary or set `SBXN_STATE_DIR` to a separate directory for testing.

## Related pages

- [CLI Reference](./CLI.md)
- [Knowledge Base Integration](./KnowledgeBase.md)
- [Status](./Status.md)
