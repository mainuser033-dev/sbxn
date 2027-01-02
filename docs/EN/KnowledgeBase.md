# Knowledge Base Integration

[English](./KnowledgeBase.md) · [Русский](../RU/KnowledgeBase.md)

A knowledge base is an external project that provides agent memory and skills. `sbxn` consumes it as read-only data and never writes to the knowledge-base repository.

## Binding model

The knowledge base is disabled by default until explicitly connected. Resolution order is:

1. explicit project binding;
2. user default knowledge base;
3. no knowledge base.

A project binding has three states:

| State | Meaning |
| --- | --- |
| `inherit` | Use the user default if one is set |
| `bound(path)` | Use the canonical path stored for this project |
| `disabled` | Disable the knowledge base even if a user default exists |

Bindings, paths, and the user default are stored in the OS state directory and keyed by the stable project ID derived from the canonical workspace path. They are not written into the project repository.

## Commands

```sh
sbxn connect <path>              # bind the current project
sbxn connect --default <path>    # set the user default
sbxn disconnect                  # disable for the current project
sbxn disconnect --default        # clear the user default
```

`sbxn connect` canonicalizes the path and verifies that it is a directory containing `agent-memory/00-core.md`. It only validates and stores the binding; it never builds images.

## Mount and container contract

When a knowledge base resolves for the project, reconcile checks that the path still exists and starts the instance container with:

- source knowledge base mounted read-only at `/opt/sbxn/kb`;
- `SBXN_KB_ENABLED=1`;
- `SBXN_KB_DIR=/opt/sbxn/kb`.

When the base is disabled, the mount is absent and `SBXN_KB_ENABLED=0`. The container signature includes the resolved knowledge-base path, so changing or clearing the binding recreates the container.

## Automatic deployment

Deployment is automatic at container start through `/usr/local/bin/sbxn-entrypoint`. The entrypoint initializes the per-project state directories and runs every `/opt/sbxn/agents/*/deploy.sh` script.

The adapter contract is:

- with `SBXN_KB_ENABLED=0`, remove previously managed adapter files and skill symlinks;
- with `SBXN_KB_ENABLED=1`, read only from `${SBXN_KB_DIR:-/opt/sbxn/kb}`;
- derive files inside the isolated project state, never in the knowledge-base repository or host project settings;
- merge with existing user settings instead of overwriting them;
- use managed markers so repeated runs do not duplicate content;
- install skills as flat links and skip conflicting paths;
- never store or log secrets.

Provider-specific paths and precedence follow the knowledge-base instructions and verified provider recommendations. See [Agents](./Agents.md) for the OpenCode, Claude Code, Codex, and Antigravity adapters.

## Boundaries

- `knowledge-base` and `sbxn` remain separate projects; integration code and documentation belong to `sbxn`.
- Canonical memory and skills remain in the knowledge-base repository.
- Session history belongs to `sbxn`, not to the knowledge base. Native provider continuity is the primary design path, but explicit host transcript import and the normalized history archive are not implemented yet; current continuity relies on persistent per-project state under `/agent-state`.
- The knowledge base is not a place for session data or machine-local paths.

## Related pages

- [CLI Reference](./CLI.md)
- [Agents](./Agents.md)
- [Architecture](./Architecture.md)
