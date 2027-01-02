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
| Claude Code | 2 | `partial` | Official CLI install fragment and read-only knowledge-base deployment are implemented. Instructions use an `@` import of the knowledge-base core; Claude auto memory is disabled through a non-destructive settings merge when the key is absent. Session continuity relies on persistent per-project state under `/agent-state`; explicit host transcript import is not implemented. The CLI version is not pinned by the module. |
| Codex | 3 | `partial` | Official CLI install fragment and read-only knowledge-base deployment are implemented. Instructions use a verbatim core copy, and the skill-description feature flag is merged into `config.toml` without overwriting existing user values. `AGENTS.override.md` takes precedence over `AGENTS.md` and is not modified. Session continuity relies on persistent per-project state under `/agent-state`; explicit host transcript import is not implemented. The CLI version is not pinned by the module. |
| Antigravity | 4 | `partial` | Official CLI install fragment and read-only knowledge-base deployment are implemented. Instructions use a verbatim core copy, and skills are linked under the personal Antigravity skill directory. Session continuity relies on persistent per-project state under `/agent-state`; explicit host transcript import is not implemented. The CLI version is not pinned by the module. |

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

## Claude Code module

Claude Code lives in `agents/claude/`. Its install fragment runs the official native installer in a temporary `HOME` and copies the binary into `/usr/local/bin/claude`. When the knowledge base is enabled, `deploy.sh`:

- writes a managed block into `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/CLAUDE.md` with the memory header and an `@` import of `${SBXN_KB_DIR:-/opt/sbxn/kb}/agent-memory/00-core.md`, escaping spaces in the import path;
- sets `"autoMemoryEnabled": false` in `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json` only when the key is absent, preserves all existing settings, and records whether it created the file so cleanup removes only what it added;
- exposes knowledge-base skills as flat symlinks in `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills`, skipping conflicting paths and removing stale managed links.

When the knowledge base is disabled, managed blocks, symlinks, and the managed auto-memory setting are removed while user content remains. Existing user settings are never overwritten; an existing `autoMemoryEnabled` value is left as is.

## Codex module

Codex lives in `agents/codex/`. Its install fragment runs the official installer into `/usr/local/bin/codex` with release packages stored under `/opt/codex`. When the knowledge base is enabled, `deploy.sh`:

- writes a managed block into `${CODEX_HOME:-$HOME/.codex}/AGENTS.md` with the memory header and a verbatim copy of `00-core.md`, preserving user content after the block;
- adds `[features] omit_skill_descriptions = false` to `${CODEX_HOME:-$HOME/.codex}/config.toml` between TOML comment markers when the key is absent; an existing `[features]` table is extended in place, and an existing `omit_skill_descriptions` value is preserved with a warning;
- exposes knowledge-base skills as flat symlinks in `$HOME/.agents/skills`, skipping conflicting paths and removing stale managed links.

`AGENTS.override.md` takes precedence over `AGENTS.md` in Codex; the module warns when that file exists and leaves it untouched. Local memories are not enabled by the module. When the knowledge base is disabled, managed blocks, config lines, and symlinks are removed while user content remains.

## Antigravity module

Antigravity lives in `agents/antigravity/`. Its install fragment runs the official CLI installer and installs `agy` into `/usr/local/bin`. When the knowledge base is enabled, `deploy.sh`:

- writes a managed block into `$HOME/.gemini/AGENTS.md` with the memory header and a verbatim copy of `00-core.md`, preserving user content after the block;
- exposes knowledge-base skills as flat symlinks in `$HOME/.gemini/config/skills`, skipping conflicting paths and removing stale managed links.

Antigravity loads global rule files cumulatively. CLI-specific skill directories (`~/.gemini/antigravity-cli/skills` and `~/.gemini/skills`) take precedence over the personal skill directory and are left untouched. When the knowledge base is disabled, managed blocks and symlinks are removed while user content remains.

## Module mechanics

Each agent is a self-contained directory under `agents/<id>/`. `build.rs` scans the directory, validates the manifest, and generates the module registry compiled into the Rust binary. Adding an agent does not require editing a shared registry file.

Agent modules never contain project tools; those belong to mise layers or base image bootstrap. Provider credentials and secrets must not be added to manifests, scripts, or images.

See [Adding an Agent Module](./AddingAnAgent.md) for the module contract.
