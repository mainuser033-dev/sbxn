# Architecture

[English](./Architecture.md) · [Русский](../RU/Architecture.md)

- Date: 2026-12-30
- Status: architecture baseline confirmed; implementation is in progress and not complete
- Scope: `sbxn` integration with the external `knowledge-base` project, agent modules, project tool environments, and history

![sbxn architecture](../images/architecture.svg)

## Overview

`sbxn` is a single Rust host binary that turns a project directory into an isolated Docker sandbox. The host keeps user configuration and build artifacts in the OS state directory, invokes only the Docker CLI at runtime, and drives a layered image chain: base sandbox, selected agent modules, then project tool environment. The project workspace is bind-mounted into the container; agent state is isolated per project and mounted separately. When a knowledge base is bound, it is mounted read-only and agent deployment scripts derive adapter files at container start.

The confirmed decisions below define the architecture contract. Current implementation scope is tracked in [Status](./Status.md); open questions are listed at the end of this page.

## Confirmed Decisions

### Project boundaries and knowledge base

1. **Project independence.** `knowledge-base` and `sbxn` remain separate projects. `sbxn` consumes the knowledge base as external read-only data; the sandbox never modifies the knowledge-base repository. Integration code and documentation belong to `sbxn`; canonical memory and skills stay in `knowledge-base`.
2. **Knowledge-base delivery.** The knowledge base is bind-mounted read-only into the sandbox. Agents must not be able to write to it. The base is disabled by default through an explicit sandbox flag; `sbxn connect` activates the binding.
3. **Automatic deployment.** Once enabled, integration deployment is automatic for the connected knowledge base and the selected agents, without selecting individual skills or integration submodules manually.
4. **Adapter rules.** Derived adapter files are isolated per project; existing settings are merged, not overwritten; secrets are not stored or logged; skills are installed flat; provider-specific paths and precedence follow the knowledge-base README and verified provider recommendations.
5. **History independence.** Agent session history belongs to `sbxn`, not to `knowledge-base`. The knowledge base is an instruction and skill source, not a store for session data.
6. **Provider guidance.** OpenCode and Claude recommendations in `prompt-recommendations` are collected and verified; Codex and Antigravity recommendations are not collected yet. Codex settings and Antigravity CLI capabilities must be verified against official sources before implementing those modules.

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
16. **Single reconcile lifecycle.** No public `sbxn build` command exists in the initial contract. `sbxn up` performs reconcile without attaching. `sbxn` performs reconcile and then attaches a shell or runs a pass-through command. Reconcile computes fingerprints and builds or recreates only missing or stale images and containers, with visible output.
17. **Layered images.** The image chain is layered: base sandbox image -> agent image -> project environment image. Changing project tools rebuilds only the project layer; changing the agent profile does not rebuild the base layer.

### Agent modules

18. **Agents are opt-in.** The base sandbox contains no agent CLIs by default. The user selects agents from a list; selecting none is valid and leaves the user free to configure the sandbox manually. Only selected agents are checked, installed, and deployed.
19. **Agent modules are independent.** Each agent is a separate module directory with its own manifest, adapter code, image install fragment, deployment script, documentation, and tests. Adding a new agent does not require editing a shared registry file. Supported agent priority: OpenCode, Claude, Codex, Antigravity.
20. **Module mechanics.** The Rust build generates the module registry by scanning agent directories, and the image recipe combines only selected agent fragments. Modules are compiled into the Rust binary and assembled into images statically; dynamic plugins are not used.
21. **Implementation order.** OpenCode is implemented first. Claude, Codex, and Antigravity are added only after explicit user commands.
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
29. **Environment resolution.** The base layer applies to every project, the user profile is an ordinary global mise layer merged into every project, and the project config has the highest precedence and can override any tool or package. Auto-detection is a proposal source only, not a runtime layer; with no explicit project config the project layer is simply empty.
30. **Explicit project environment.** A versioned `mise.toml` is the primary source for a project's tool environment; `mise.lock` is recommended for reproducible builds. Auto-detection is the fallback source when no explicit project environment exists.
31. **Auto-detection.** Auto-detection is enabled by default and can be disabled. It never installs anything automatically. It uses mise idiomatic version files (`.python-version`, `.nvmrc`, `.node-version`, `rust-toolchain.toml`, `.tool-versions`) and existing mise config to propose tools, system packages, and versions with the reason for each suggestion. The user selects any subset, or rejects all suggestions.
32. **Destination of suggestions.** Accepted auto-detection suggestions are written either into the project `mise.toml` or into the user profile mise config. Both are normal mise layers, so the profile applies to every project unless overridden by the project config.
33. **Editable layers and interactive manager.** `sbxn` stores the base and profile mise configs in its state directory and edits the project's `mise.toml`. An interactive manager allows adding, excluding, and moving items between layers, translating operations to mise config edits (`[tools]`, `[bootstrap.packages]`). Moving an item to the base layer affects all projects; moving it to the profile applies it to every project unless overridden; moving it to the project layer affects only the current project. Changes take effect on the next reconcile through image fingerprints.
34. **Removal warnings and confirmation.** Tools are not locked into a layer. This includes the mandatory base/bootstrap set: the user may remove any tool or package, including bootstrap components, after an explicit warning about the consequences and a `[y/N]` confirmation that defaults to No. The resulting image or sandbox may be unusable; `sbxn status` and diagnostics must show the degraded state.
35. **Strict non-root agent.** The agent inside the container is strictly non-root. There is no `sudo`, setuid escalation, or root shell exposed to the agent. Container initialization may run as root only to prepare ownership and then drop privileges; interactive and pass-through commands run as the mapped host user.
36. **Build-time system tools.** System packages and toolchains are installed during image build or reconcile by mise (`mise install`, `mise bootstrap packages apply`), not by the agent into a running container. Project dependencies (pip/uv, Cargo, npm, Go modules, and similar) are installed by the agent with the project's normal package managers.
37. **Normal tool access.** During image build `sbxn` resolves real binary paths with `mise bin-paths` and exposes them as managed symlinks in `/usr/local/bin`. No runtime shims, MCP wrapping, or proxy layer is required for Git, compilers, or other CLI tools.
38. **Environment module.** Tool provisioning is a thin `environment` adapter over mise: it maps layers to mise configs, runs mise during base and project image builds, computes fingerprints over layer configs, lockfiles, and the pinned mise version, and parses mise output for provenance, status, and diagnostics.
39. **Supply chain and execution limits.** The mise version is pinned in the base image; tool versions are reproducible through `mise.lock`; layer configs are trusted inputs. `sbxn` runs only mise installation and package-bootstrap steps during image builds and never executes project-defined mise tasks or hooks during reconcile.

## Open Questions

### Q1. Environment commands and interactive manager

The format is settled: project `mise.toml` with optional `mise.lock` and `.tool-versions`; base and profile are mise TOML configs stored in the `sbxn` state directory. What remains open is the command names and UX of the interactive manager (`sbxn tools`, `sbxn env`, or similar), the exact add/remove/move operations, and the `[y/N]` confirmation flow.

### Q2. Auto-detection controls and memory

The following details remain open:
- scope of the disable switch (global, per-project, or both);
- where accepted and rejected suggestions are stored so users are not asked repeatedly;
- how re-scanning is triggered when project files change;
- non-interactive behavior when suggestions are pending.

Expected default: no automatic installation; pending suggestions are visible in status and can be reviewed later.

### Q3. Services and capabilities

Tools are not the same as services. The design for databases, Docker-in-Docker or Docker socket access, GPU, browser automation, and other capabilities is not decided. The host Docker socket must not be exposed by default; any opt-in mechanism needs a separate security decision.

### Q4. Credentials and secrets inside the sandbox

System tools are installed at build time, but agents still need credentials for model providers, private Git remotes, package registries, and signing. The injection mechanism is not decided. Secrets must not be baked into images or committed to project files; likely sources are environment variables, mounted files, or explicit agent forwarding.

### Q5. History details

Native history continuity is primary. The optional normalized archive still needs a schema, storage layout, and read-only mount point (for example `/opt/sbxn/history` is only a proposal). The exact OpenCode native sync workflow and later provider adapters must be verified against official commands before implementation. Codex CLI session behavior and Antigravity CLI availability are still unverified.

### Q6. Linux UID/GID mapping details

The agent must be non-root; container initialization must map the host UID/GID without destructive `chown` on host files. The concrete image mechanism (for example a root init step that adjusts the runtime user and then drops privileges) still needs verification against Arch Linux, Windows Docker Desktop, and macOS Docker Desktop.

### Q7. Installation and release channels

A ready-to-use binary release channel and `cargo install` from Git are both proposed. The final set of supported targets, CI matrix, and release artifact layout has not been confirmed.

### Q8. Cross-platform build artifacts

The sandbox is Linux. Project artifacts such as `.venv`, `node_modules`, and `target` generated inside the container may be incompatible with host Windows or macOS tooling. The project may need optional isolation for platform-specific build directories or an explicit policy that the sandbox is the authoritative build environment.
