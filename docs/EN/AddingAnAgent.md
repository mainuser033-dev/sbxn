# Adding an Agent Module

[English](./AddingAnAgent.md) · [Русский](../RU/AddingAnAgent.md)

Agent modules are self-contained directories under `agents/<id>/`. The Rust build script scans that directory, validates the manifest, and generates the module registry and selected-agent Dockerfile fragments. Do not edit a shared registry file.

## Steps

1. Create `agents/<id>/` using lowercase letters, digits, and hyphens only. The directory name must equal the manifest `id`.
2. Add `agent.toml`:

   ```toml
   id = "example"
   name = "Example Agent"
   status = "partial" # implemented | partial | planned
   summary = "Short description shown by sbxn agents"
   ```

3. Add `mod.rs` exposing a `static MODULE` that implements `crate::agents::AgentModule`:

   ```rust
   use crate::agents::AgentModule;

   pub struct ExampleModule;

   pub static MODULE: ExampleModule = ExampleModule;

   impl AgentModule for ExampleModule {
       fn install_dockerfile(&self) -> &'static str {
           include_str!("install.dockerfile")
       }

       fn deploy_script(&self) -> &'static str {
           include_str!("deploy.sh")
       }
   }
   ```

4. Add `install.dockerfile` containing only Dockerfile instructions that install the agent CLI inside the agent image (for example `RUN ...`). Assume the base image, `/usr/local/bin/mise`-managed tools, and `bash` are present. Install binaries into `/usr/local/bin` and clean temporary downloads.
5. Add `deploy.sh`. It runs at container start from `/usr/local/bin/sbxn-entrypoint` and must be idempotent and safe when `SBXN_KB_ENABLED=0` (remove previously managed adapter files and symlinks). When `SBXN_KB_ENABLED=1`, read the read-only knowledge base from `${SBXN_KB_DIR:-/opt/sbxn/kb}` and follow `knowledge-base/README.md`: verbatim core copy where the provider does not expand `@` imports, flat skill links in the provider's native location, merge into existing user settings without overwriting them, and never store or log secrets. Use managed markers so repeated runs do not duplicate content.
6. Verify the module builds and the registry sees it:

   ```sh
   cargo test
   cargo run -- agents list
   bash -n agents/<id>/deploy.sh
   ```

7. Update [Agents](./Agents.md), [Agents (Russian)](../RU/Agents.md), and the agent's documentation/tests. Keep English and Russian docs in sync.

## Rules

- Agent modules never contain project tools; those belong to mise layers (`base`, `profile`, `project`) or the base image bootstrap.
- Do not add provider credentials or secrets to manifests, scripts, or images.
- Only implement agents in the agreed priority order (OpenCode, Claude, Codex, Antigravity), and only after an explicit user request.
- A module with known gaps must use `status = "partial"` and list the gaps in the status files.
