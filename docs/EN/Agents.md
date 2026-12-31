# Agents

[English](./Agents.md) · [Русский](../RU/Agents.md)

Agents are opt-in modules. The base sandbox contains no agent CLIs by default; selecting no agents is valid and leaves the sandbox for manual configuration.

## Selection

The agent profile is global and shared by all projects:

```sh
sbxn agents list            # show available agents and selection
sbxn agents set opencode    # set the profile
sbxn agents set             # clear the profile
```

Only implemented or partial agents can be selected. Planned agents are listed but cannot be selected yet. Only selected agents are assembled into the agent image and receive knowledge-base deployment scripts.

## Module status

Checked: 2026-12-31.

| Agent | Priority | Status | Gaps |
| --- | --- | --- | --- |
| OpenCode | 1 | `partial` | Official CLI install fragment and read-only knowledge-base deployment are implemented. Session continuity relies on persistent per-project state under `/agent-state`; explicit host transcript import and extra provider adapters are not implemented. The CLI version is not pinned by the module. |
| Claude | 2 | `planned` | Added only on explicit user request. |
| Codex | 3 | `planned` | Added only on explicit user request; official recommendations are not collected yet. |
| Antigravity | 4 | `planned` | Added only on explicit user request; official recommendations and CLI capabilities are not collected yet. |

## OpenCode module

OpenCode lives in `agents/opencode/`:

- `agent.toml` — manifest with `id`, `name`, `status`, and `summary`;
- `install.dockerfile` — Dockerfile fragment that installs the OpenCode CLI into `/usr/local/bin`;
- `deploy.sh` — idempotent container-start adapter;
- `mod.rs` — module implementation exposing the install fragment and deploy script.

When the knowledge base is enabled, `deploy.sh`:

- places the knowledge-base core verbatim into `$XDG_CONFIG_HOME/opencode/AGENTS.md` between managed markers;
- preserves existing user content in that file;
- exposes knowledge-base skills as flat symlinks in `$HOME/.agents/skills`, skipping conflicting paths and removing stale managed links.

When the knowledge base is disabled, it removes managed blocks and symlinks while leaving user content intact. In the container, state directories resolve under `/agent-state`.

## Module mechanics

Each agent is a self-contained directory under `agents/<id>/`. `build.rs` scans the directory, validates the manifest, and generates the module registry compiled into the Rust binary. Adding an agent does not require editing a shared registry file.

Agent modules never contain project tools; those belong to mise layers or base image bootstrap. Provider credentials and secrets must not be added to manifests, scripts, or images.

See [Adding an Agent Module](./AddingAnAgent.md) for the module contract.
