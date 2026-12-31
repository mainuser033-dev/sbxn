#!/usr/bin/env bash
set -euo pipefail

STATE_ROOT="${SBXN_AGENT_STATE:-/agent-state}"

export HOME="${STATE_ROOT}/home"
export XDG_CONFIG_HOME="${STATE_ROOT}/config"
export XDG_DATA_HOME="${STATE_ROOT}/data"
export XDG_STATE_HOME="${STATE_ROOT}/state"
export XDG_CACHE_HOME="${STATE_ROOT}/cache"
export CLAUDE_CONFIG_DIR="${STATE_ROOT}/claude"
export CODEX_HOME="${STATE_ROOT}/codex"
export TMPDIR="${STATE_ROOT}/tmp"

mkdir -p \
  "${HOME}" \
  "${XDG_CONFIG_HOME}" \
  "${XDG_DATA_HOME}" \
  "${XDG_STATE_HOME}" \
  "${XDG_CACHE_HOME}" \
  "${CLAUDE_CONFIG_DIR}" \
  "${CODEX_HOME}" \
  "${TMPDIR}"

# Agent deployment scripts are idempotent. Even with the knowledge base
# disabled they run to strip previously derived adapter files.
for script in /opt/sbxn/agents/*/deploy.sh; do
  [ -f "${script}" ] || continue
  if ! bash "${script}"; then
    echo "sbxn: warning: agent deployment failed: ${script}" >&2
  fi
done

if [ "$#" -eq 0 ]; then
  exec bash
fi
exec "$@"
