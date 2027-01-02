# Architecture

[English](./Architecture.md) · [Русский](../RU/Architecture.md)

- Date: 2027-01-02
- Status: architecture baseline confirmed; implementation is in progress and not complete
- Scope: `sbxn` integration with the external `knowledge-base` project, agent modules, project tool environments, and history

![sbxn architecture](../images/architecture.svg)

## Overview

`sbxn` is a single Rust host binary that turns a project directory into isolated Docker sandboxes. The host keeps user configuration, tool layers, and per-project agent state in the OS state directory, stores container configuration in Docker labels and build contexts in the OS temporary directory, invokes only the Docker CLI at runtime, and drives a layered image chain: base sandbox, selected agent modules, then project tool environment. The project workspace is bind-mounted into each container; agent state is isolated per project and mounted separately. When a knowledge base is bound, it is mounted read-only and agent deployment scripts derive adapter files at container start.

The confirmed decisions below define the architecture contract. Current implementation scope is tracked in [Status](./Status.md); open questions are listed at the end of this page.

## Confirmed Decisions

### Project boundaries and knowledge base

1. **Project independence.** `knowledge-base` and `sbxn` remain separate projects. `sbxn` consumes the knowledge base as external read-only data; the sandbox never modifies the knowledge-base repository. Integration code and documentation belong to `sbxn`; canonical memory and skills stay in `knowledge-base`.
2. **Knowledge-base delivery.** The knowledge base is bind-mounted read-only into the sandbox. Agents must not be able to write to it. The base is disabled by default through an explicit sandbox flag; `sbxn connect` activates the binding.
3. **Automatic deployment.** Once enabled, integration deployment is automatic for the connected knowledge base and the selected agents, without selecting individual skills or integration submodules manually.
4. **Adapter rules.** Derived adapter files are isolated per project; existing settings are merged, not overwritten; secrets are not stored or logged; skills are installed flat; provider-specific paths and precedence follow the knowledge-base README and verified provider recommendations.
5. **History independence.** Agent session history belongs to `sbxn`, not to `knowledge-base`. The knowledge base is an instruction and skill source, not a store for session data.
6. **Provider guidance.** Provider guidance from the knowledge-base README and official provider sources is collected and verified for OpenCode, Claude Code, Codex, and Antigravity. Modules with known gaps stay marked `partial` in [Agents](./Agents.md).

### Host CLI and runtime

7. **Host CLI language.** `sbxn` is written in Rust as a cross-platform binary for Arch Linux, Windows 11, and macOS, without Bash or PowerShell as a host runtime dependency.
8. **Container runtime.** Docker CLI only. Docker Compose is not part of the runtime contract; Podman support is not required.
9. **Default `sbxn` invocation.** `sbxn` opens an interactive shell in the sandbox and supports pass-through commands (`sbxn <command>`).
10. **Shell inside the image.** Shell scripts remain acceptable inside the Linux container for entrypoint tasks and small runtime helpers; the host CLI is Rust.

### Configuration, bindings, and lifecycle

11. **Knowledge-base resolution.** Resolution order is: explicit project binding > user default knowledge base > no base. A project binding has three states: `inherit`, `bound(path)`, and `disabled`.
12. **Knowledge-base commands.** `sbxn connect <path>` binds the current project to a base, `sbxn connect --default <path>` sets the user default, `sbxn disconnect` explicitly disables the base in the current project, and `sbxn disconnect --default` clears the user default.
13. **Binding storage.** Project bindings, the user default, and the agent profile are stored in the user state directory according to OS conventions, keyed by a stable ID derived from the canonical workspace path. Absolute paths and machine-local bindings are not written into project repositories.
14. **Agent selection scope.** Agent selection is a global user profile shared by all projects.
15. **No build during connect.** `sbxn connect` only validates and records the knowledge-base binding; it never builds an image.
16. **Single reconcile lifecycle.** No public `sbxn build` command exists in the initial contract. `sbxn up` performs reconcile of the selected instance without attaching, `sbxn down` removes only container instances, and `sbxn` performs reconcile then attaches a shell or runs a pass-through command. Reconcile computes fingerprints and builds, starts, or recreates only missing or stale images and the selected container, printing progress for each stage and streaming live Docker build output.
17. **Layered images.** The image chain is layered: base sandbox image -> agent image -> project environment image. Changing project tools rebuilds only the project layer; changing the agent profile does not rebuild the base layer.

### Agent modules

18. **Agents are opt-in.** The base sandbox contains no agent CLIs by default. The user selects agents from a list; selecting none is valid and leaves the user free to configure the sandbox manually. Only selected agents are checked, installed, and deployed.
19. **Agent modules are independent.** Each agent is a separate module directory with its own manifest, adapter code, image install fragment, deployment script, documentation, and tests. Adding a new agent does not require editing a shared registry file. Supported agent priority: OpenCode, Claude, Codex, Antigravity.
20. **Module mechanics.** The Rust build generates the module registry by scanning agent directories, and the image recipe combines only selected agent fragments. Modules are compiled into the Rust binary and assembled into images statically; dynamic plugins are not used.
21. **Implementation order.** OpenCode is implemented first, followed by Claude Code, Codex, and Antigravity. Additional agents are added only after explicit user commands.
22. **Agent status tracking.** A separate status file, similar to `prompt-recommendations`, records which agents are fully implemented, which are partial with known gaps, and which are planned.
23. **Documentation.** Documentation lives in `docs/EN/` and `docs/RU/` with a shared landing page in `docs/README.md`; the guide for adding a new agent is bilingual. The repository README stays in English per the knowledge-base rules.

### History

24. **Native continuity first.** Native provider mechanisms are the primary and default history path when the knowledge base is connected. Attempts to pull session history are best-effort and never block sandbox startup. Failure to synchronize history is reported as a warning.
25. **Optional normalized archive.** A universal normalized thread archive is a separate optional module, disabled by default. It exists for users who need a provider-neutral, readable, or searchable history and should not duplicate provider data by default.
26. **Source safety.** Host session data is never modified. Native imports write only into isolated project state. Raw transcripts may contain secrets; `--sanitize` or equivalent official mechanisms are used where available, and limitations are documented.

### Project tool environments

27. **Agents must have project tools.** The sandbox provides the tools and toolchains a project needs, not only the agent CLIs.
28. **Tool provisioning delegated to mise.** mise is the single engine for toolchains and system packages; `sbxn` does not implement its own version resolver or language installers. Layers map to native mise config scopes:
    - **base layer**: system mise config (`/etc/mise/config.toml`) baked into the base image and managed by `sbxn`; changes rebuild the base image;
    - **agent layer**: selected agent CLIs and their service dependencies installed in the agent image; ordinary tools are not placed there;
    - **user profile**: global mise config (`~/.config/mise/config.toml`) managed by `sbxn` and injected into the project layer build;
    - **project environment**: the project's versioned `mise.toml`, plus `mise.lock` and `.tool-versions` when present.
    mise resolves and merges layers in its native order: system base < global profile < project config.
29. **Environment resolution.** The base layer applies to every project, the user profile is an ordinary global mise layer merged into every project, `.tool-versions` is an explicit project layer with lower priority than `mise.toml`, and the project `mise.toml` has the highest precedence. Effective resolution order is `base.toml` < `profile.toml` < `.tool-versions` < `mise.toml`; packages are read only from the TOML layers. Auto-detection is a proposal source only, not a runtime layer. `sbxn status` and `sbxn tools` use the same resolver so their effective lists cannot diverge.
30. **Explicit project environment.** A versioned `mise.toml` is the primary source for a project's tool environment; `mise.lock` is recommended for reproducible builds. `.tool-versions` is recognized as an explicit project tool layer below `mise.toml`. Accepted project edits and suggestions are written to `mise.toml`, never to `.tool-versions`; existing `.tool-versions` entries can be removed or moved while comments and line endings are preserved.
31. **Auto-detection.** Version-file detection and manifest heuristics are always enabled and cannot be disabled. Detection never installs anything automatically. Version-file rules: `.python-version` -> `python`, `.nvmrc` or `.node-version` -> `node`, `rust-toolchain.toml` `[toolchain].channel` -> `rust`. Manifest rules: `package.json` -> `node latest`; `pyproject.toml` or `requirements.txt` -> `python latest` (first existing wins); `Cargo.toml` -> `rust latest`; `go.mod` -> `go` with the `go` directive version or `latest`. Version-file suggestions take priority over manifest suggestions for the same tool, duplicates are never produced, already declared tools are skipped, and `.tool-versions` is an explicit layer rather than a suggestion source. Each suggestion carries its source, origin, and reason. The user accepts any subset in `sbxn tools edit` or accepts pending suggestions with `sbxn tools add --detected`.
32. **Stateless detection.** Suggestions are recomputed on every scan as a pure function of workspace files and the effective environment. There is no decisions file, manifest-detection setting, first-run question, or reset action; accepting a suggestion removes it once the declaration exists, while an unaccepted suggestion reappears while its source remains. An unreadable or malformed individual source produces a warning and allows other sources to continue. Detection never writes state or project files. Accepted suggestions are written only to the project `mise.toml` or the user `profile.toml`.
33. **Editable layers, CLI, and interactive manager.** `sbxn` stores the base and profile mise configs in its state directory and edits the project's `mise.toml`. The CLI provides `sbxn tools` / `sbxn tools list`, `sbxn tools edit`, `sbxn tools add`, `sbxn tools remove`, and `sbxn tools move`. Add defaults to the project layer; remove defaults to the effective declaration; move defaults to the effective source. Layer edits preserve comments and formatting, remove empty `[tools]`, `[bootstrap.packages]`, and empty parent `[bootstrap]` tables unless comments exist, and preserve comments and line endings in `.tool-versions`. Multi-file moves stage same-directory temporary files, replace each file, and roll back already replaced files if a later replacement fails. The interactive manager is a numbered terminal UI (not a full-screen TUI) that shows the effective environment and pending suggestions and supports add, exact-declaration remove and move, suggestions, listing declarations, and quit; EOF exits without changes. Moving an item to the base layer affects all projects; moving it to the profile applies it to every project unless overridden; moving it to the project layer affects only the current project. Changes take effect on the next reconcile through image fingerprints.
34. **Removal warnings and confirmation.** Tools are not locked into a layer. This includes the mandatory base/bootstrap set: the user may remove any tool or package, including bootstrap components, after an explicit warning about the consequences and a `[y/N]` confirmation that defaults to No. Every remove command confirms; moves confirm when the source or target layer is shared. Shared-layer operations warn that they affect every project using that layer, and package removals warn that the sandbox may degrade. `--noconfirm` skips confirmation like package managers; without a TTY and without `--noconfirm`, commands fail before changing files. The resulting image or sandbox may be unusable; `sbxn status` and diagnostics must show the degraded state.
35. **Strict non-root agent.** The agent inside the container is strictly non-root. There is no `sudo`, setuid escalation, or root shell exposed to the agent. Container initialization may run as root only to prepare ownership and then drop privileges; interactive and pass-through commands run as the mapped host user.
36. **Build-time system tools.** System packages and toolchains are installed during image build or reconcile by mise (`mise install`, `mise bootstrap packages apply`), not by the agent into a running container. Project dependencies (pip/uv, Cargo, npm, Go modules, and similar) are installed by the agent with the project's normal package managers.
37. **Normal tool access.** During image build `sbxn` resolves real binary paths with `mise bin-paths` and exposes them as managed symlinks in `/usr/local/bin`. No runtime shims, MCP wrapping, or proxy layer is required for Git, compilers, or other CLI tools.
38. **Environment module.** Tool provisioning is a thin `environment` adapter over mise: it resolves effective tools and packages directly from layer configs, computes fingerprints over layer configs, lockfiles, and the pinned mise version, and generates Dockerfiles that run mise installation and package-bootstrap steps during base and project image builds. `tools`, `status`, and auto-detection share the same resolver.
39. **Supply chain and execution limits.** The mise version is pinned in the base image; tool versions are reproducible through `mise.lock`; layer configs are trusted inputs. `sbxn` runs only mise installation and package-bootstrap steps during image builds and never executes project-defined mise tasks or hooks during reconcile.
40. **Docker diagnostics.** `sbxn` distinguishes three Docker states by probing with `docker info`: CLI unavailable, CLI available but Engine unavailable, and Ready. `status` prints an actionable hint for unavailable states and reports image and container state as unknown instead of `not built` or a false container state. Local knowledge-base and layer warnings remain independent of Docker state.
41. **Build isolation and locking.** Each image build materializes a unique temporary context under `<system-temp>/sbxn/contexts/sbxn-ctx-<pid>-<counter>-<kind>` and removes it on success, error, panic, or normal exit via RAII. The context carries an ownership lock so the next reconcile can immediately remove abandoned contexts; directories without a lock marker are removed only after an age threshold. The context path is excluded from fingerprints. A per-tag file lock under `<state>/run/locks` serializes concurrent builds of the same tag while different tags can proceed in parallel.

### Container instances, resilience, and state

42. **Instance identity.** A project may run multiple independent containers simultaneously. The instance name comes from `-i`/`--instance`, then `SBXN_INSTANCE`, then `default`, and must match `[a-z0-9][a-z0-9_-]{0,31}`. The default instance keeps the container name `sbxn-<project-id>`; other instances use `sbxn-<project-id>-<instance>`. Containers carry `sbxn.project`, `sbxn.instance`, and `sbxn.signature` labels; the instance list is read from Docker by label without a host-side instance registry.
43. **Disposable executor and shared state.** Every instance mounts the same project workspace read-write at `/workspace` and the same `<state>/projects/<project-id>/agent-state` read-write at `/agent-state`. There is no per-instance host state. Removing or recreating a container never discards workspace or agent state; containers run with `--restart unless-stopped` so running instances return after a Docker Engine restart. `sbxn down` removes only containers and never workspace, agent state, or images.
44. **Per-instance reconciliation and locking.** Reconcile uses an instance lock at `<state>/run/locks/container-<project-id>-<instance>.lock` and reuses a running matching container, starts a stopped one, creates a missing one, or removes and recreates only a stale instance. Other instances are untouched. Image locks are acquired before the instance lock and released before container work, so there are no nested image/container locks. A failed `docker exec` is never retried automatically; the process returns its exit code. An unavailable Docker Engine produces an actionable error without changing files or containers.
45. **Minimal state and read-only inspection.** Persistent state contains only `config.json` (schema version, KB bindings, global agent profile), managed tool layers, and per-project agent state. Container configuration lives in Docker labels, build contexts live in the OS temporary directory, and lock files under `<state>/run/locks` are transient. `sbxn status`, `sbxn agents list`, and `sbxn tools list` never create or modify files in state or workspace and never prompt. Config writes use a lock on read-modify-write and a unique temporary file plus rename.

## Open Questions

### Q1. Services and capabilities

Tools are not the same as services. The design for databases, Docker-in-Docker or Docker socket access, GPU, browser automation, and other capabilities is not decided. The host Docker socket must not be exposed by default; any opt-in mechanism needs a separate security decision.

### Q4. Credentials and secrets inside the sandbox

System tools are installed at build time, but agents still need credentials for model providers, private Git remotes, package registries, and signing. The injection mechanism is not decided. Secrets must not be baked into images or committed to project files; likely sources are environment variables, mounted files, or explicit agent forwarding.

### Q5. History details

Native history continuity is primary. The optional normalized archive still needs a schema, storage layout, and read-only mount point (for example `/opt/sbxn/history` is only a proposal). Persistent per-project state under `/agent-state` is in place for the implemented modules; explicit host transcript import and provider-specific native sync workflows remain to be verified against official commands.

### Q6. Linux UID/GID mapping details

The agent must be non-root; container initialization must map the host UID/GID without destructive `chown` on host files. The concrete image mechanism (for example a root init step that adjusts the runtime user and then drops privileges) still needs verification against Arch Linux, Windows Docker Desktop, and macOS Docker Desktop.

### Q7. Installation and release channels

A ready-to-use binary release channel and `cargo install` from Git are both proposed. The final set of supported targets, CI matrix, and release artifact layout has not been confirmed.

### Q8. Cross-platform build artifacts

The sandbox is Linux. Project artifacts such as `.venv`, `node_modules`, and `target` generated inside the container may be incompatible with host Windows or macOS tooling. The project may need optional isolation for platform-specific build directories or an explicit policy that the sandbox is the authoritative build environment.
