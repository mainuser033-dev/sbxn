#!/usr/bin/env bash
set -e

PROJECT_ID="${SBXN_PROJECT_ID:-default}"
BASE_DIR="/agent-state/projects/${PROJECT_ID}"

mkdir -p \
  "${BASE_DIR}/config" \
  "${BASE_DIR}/data" \
  "${BASE_DIR}/state" \
  "${BASE_DIR}/cache" \
  "${BASE_DIR}/claude" \
  "${BASE_DIR}/codex"

export XDG_CONFIG_HOME="${BASE_DIR}/config"
export XDG_DATA_HOME="${BASE_DIR}/data"
export XDG_STATE_HOME="${BASE_DIR}/state"
export XDG_CACHE_HOME="${BASE_DIR}/cache"
export CLAUDE_CONFIG_DIR="${BASE_DIR}/claude"
export CODEX_HOME="${BASE_DIR}/codex"

exec "$@"

