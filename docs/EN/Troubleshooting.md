# Troubleshooting

[English](./Troubleshooting.md) · [Русский](../RU/Troubleshooting.md)

Start diagnostics with:

```sh
sbxn status
```

`status` shows bindings, project ID, selected agents, mise layers, image fingerprints, container state, and warnings. It works without Docker, but image and container details require the Docker CLI.

## Docker CLI is missing

Error:

```text
Docker CLI was not found in PATH; sbxn requires Docker CLI for reconcile
```

Install Docker CLI and make sure `docker --version` works in the same shell. Only `up`, `sbxn`, and pass-through commands invoke Docker; `connect`, `disconnect`, `status`, `agents`, and `tools` work without it.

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

## Skills are skipped

OpenCode deployment skips a skill when a conflicting path or non-managed symlink already exists:

```text
sbxn: skipping skill <name>: conflicting path at <path>
```

The adapter never overwrites unknown user files or symlinks. Remove or rename the conflicting entry in the project's agent state, then restart the container or run `sbxn up` to recreate it if needed.

## Changes do not trigger a rebuild

Reconcile rebuilds only images whose fingerprints changed. Check `sbxn status` for layer paths and image fingerprints. Typical reasons for no rebuild:

- project tool files are not named `mise.toml`, `mise.lock`, or `.tool-versions` in the project root;
- the edited file belongs to a different project;
- the container signature did not change.

Edit the relevant layer, then run `sbxn up`. Base, agent, and project layers rebuild in order only when their own inputs change.

## Empty base layer warning

Warning:

```text
base layer is empty; the sandbox may be missing bootstrap packages
```

The base mise layer in `<state>/tools/base.toml` has no tools or `[bootstrap.packages]`. Inspect layers with `sbxn tools`; restore the required entries in the base layer and run `sbxn up`, or recreate the default file if it was unintentionally emptied.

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
