#!/usr/bin/env bash
set -euo pipefail

KB_ENABLED="${SBXN_KB_ENABLED:-0}"
KB_DIR="${SBXN_KB_DIR:-/opt/sbxn/kb}"
BEGIN_MARKER="<!-- sbxn:knowledge-base:begin -->"
END_MARKER="<!-- sbxn:knowledge-base:end -->"

CONFIG_DIR="${CLAUDE_CONFIG_DIR:-$HOME/.claude}"
INSTRUCTIONS_FILE="${CONFIG_DIR}/CLAUDE.md"
SETTINGS_FILE="${CONFIG_DIR}/settings.json"
AUTO_MEMORY_MARKER="${CONFIG_DIR}/.sbxn-auto-memory-managed"
SKILLS_DIR="${CONFIG_DIR}/skills"
MEMORY_DIR="${KB_DIR}/agent-memory"

strip_managed_block() {
    local file="$1"
    [ -f "$file" ] || return 0
    local tmp="${file}.sbxn-tmp"
    awk -v begin="$BEGIN_MARKER" -v end="$END_MARKER" '
        $0 == begin { skip = 1; next }
        skip && $0 == end { skip = 0; next }
        !skip { print }
    ' "$file" > "$tmp"
    mv "$tmp" "$file"
}

remove_managed_skills() {
    [ -d "$SKILLS_DIR" ] || return 0
    local link target
    for link in "$SKILLS_DIR"/*; do
        [ -L "$link" ] || continue
        target="$(readlink "$link" || true)"
        case "$target" in
            "${KB_DIR}/agent-skills/"*)
                rm -f "$link"
                ;;
        esac
    done
    rmdir "$SKILLS_DIR" 2>/dev/null || true
}

restore_auto_memory_setting() {
    [ -f "$AUTO_MEMORY_MARKER" ] || return 0
    if [ ! -f "$SETTINGS_FILE" ]; then
        rm -f "$AUTO_MEMORY_MARKER"
        return 0
    fi
    if ! command -v jq >/dev/null 2>&1; then
        echo "sbxn: warning: jq not found; cannot clean ${SETTINGS_FILE}" >&2
        return 0
    fi
    if ! jq -e 'type == "object"' "$SETTINGS_FILE" >/dev/null 2>&1; then
        echo "sbxn: warning: skipping ${SETTINGS_FILE}: expected a JSON object" >&2
        return 0
    fi

    local marker_state tmp="${SETTINGS_FILE}.sbxn-tmp"
    marker_state="$(cat "$AUTO_MEMORY_MARKER" 2>/dev/null || true)"
    if jq -e '.autoMemoryEnabled == false' "$SETTINGS_FILE" >/dev/null 2>&1; then
        if ! jq 'del(.autoMemoryEnabled)' "$SETTINGS_FILE" > "$tmp"; then
            rm -f "$tmp"
            echo "sbxn: warning: failed to clean ${SETTINGS_FILE}" >&2
            return 0
        fi
        chmod --reference="$SETTINGS_FILE" "$tmp" 2>/dev/null || true
        mv "$tmp" "$SETTINGS_FILE"
        if [ "$marker_state" = "created" ] && [ "$(jq -c . "$SETTINGS_FILE" 2>/dev/null || true)" = "{}" ]; then
            rm -f "$SETTINGS_FILE"
        fi
    fi
    rm -f "$AUTO_MEMORY_MARKER"
}

ensure_auto_memory_setting() {
    local marker_exists=0 existed=0
    if [ -f "$AUTO_MEMORY_MARKER" ]; then
        marker_exists=1
    fi
    if [ -f "$SETTINGS_FILE" ]; then
        existed=1
    fi

    if [ "$existed" = 1 ]; then
        if ! command -v jq >/dev/null 2>&1; then
            echo "sbxn: warning: jq not found; cannot merge ${SETTINGS_FILE}" >&2
            return 0
        fi
        if ! jq -e 'type == "object"' "$SETTINGS_FILE" >/dev/null 2>&1; then
            echo "sbxn: warning: skipping ${SETTINGS_FILE}: expected a JSON object" >&2
            return 0
        fi
        if jq -e 'has("autoMemoryEnabled")' "$SETTINGS_FILE" >/dev/null 2>&1; then
            if [ "$marker_exists" = 1 ] && jq -e '.autoMemoryEnabled == true' "$SETTINGS_FILE" >/dev/null 2>&1; then
                rm -f "$AUTO_MEMORY_MARKER"
            fi
            return 0
        fi
        if [ "$marker_exists" = 1 ]; then
            rm -f "$AUTO_MEMORY_MARKER"
            return 0
        fi

        local tmp="${SETTINGS_FILE}.sbxn-tmp"
        if ! jq '.autoMemoryEnabled = false' "$SETTINGS_FILE" > "$tmp"; then
            rm -f "$tmp"
            echo "sbxn: warning: failed to update ${SETTINGS_FILE}" >&2
            return 0
        fi
        chmod --reference="$SETTINGS_FILE" "$tmp" 2>/dev/null || true
        mv "$tmp" "$SETTINGS_FILE"
        printf 'existing\n' > "$AUTO_MEMORY_MARKER"
        return 0
    fi

    if [ "$marker_exists" = 1 ]; then
        rm -f "$AUTO_MEMORY_MARKER"
    fi
    if ! command -v jq >/dev/null 2>&1; then
        echo "sbxn: warning: jq not found; cannot create ${SETTINGS_FILE}" >&2
        return 0
    fi

    local tmp="${SETTINGS_FILE}.sbxn-tmp"
    if ! jq -n '{autoMemoryEnabled: false}' > "$tmp"; then
        rm -f "$tmp"
        echo "sbxn: warning: failed to create ${SETTINGS_FILE}" >&2
        return 0
    fi
    chmod 600 "$tmp" 2>/dev/null || true
    mv "$tmp" "$SETTINGS_FILE"
    printf 'created\n' > "$AUTO_MEMORY_MARKER"
}

if [ "$KB_ENABLED" != "1" ]; then
    strip_managed_block "$INSTRUCTIONS_FILE"
    if [ -f "$INSTRUCTIONS_FILE" ] && [ ! -s "$INSTRUCTIONS_FILE" ]; then
        rm -f "$INSTRUCTIONS_FILE"
    fi
    restore_auto_memory_setting
    remove_managed_skills
    exit 0
fi

CORE_FILE="${MEMORY_DIR}/00-core.md"
if [ ! -f "$CORE_FILE" ]; then
    echo "sbxn: knowledge base is enabled but ${CORE_FILE} is missing" >&2
    exit 1
fi

mkdir -p "$CONFIG_DIR" "$SKILLS_DIR"
ensure_auto_memory_setting

strip_managed_block "$INSTRUCTIONS_FILE"
USER_CONTENT_FILE="${INSTRUCTIONS_FILE}.sbxn-user"
if [ -f "$INSTRUCTIONS_FILE" ]; then
    cp "$INSTRUCTIONS_FILE" "$USER_CONTENT_FILE"
else
    : > "$USER_CONTENT_FILE"
fi

IMPORT_PATH="${CORE_FILE// /\\ }"
TMP_FILE="${INSTRUCTIONS_FILE}.sbxn-tmp"
{
    printf '%s\n' "$BEGIN_MARKER"
    printf 'Personal memory. Topic directory: `%s/`. Read topics on triggers from the core.\n\n' "$MEMORY_DIR"
    printf '@%s\n' "$IMPORT_PATH"
    printf '%s\n' "$END_MARKER"
    cat "$USER_CONTENT_FILE"
} > "$TMP_FILE"
mv "$TMP_FILE" "$INSTRUCTIONS_FILE"
rm -f "$USER_CONTENT_FILE"

declare -A WANTED=()
while IFS= read -r skill_file; do
    skill_dir="$(dirname "$skill_file")"
    skill_name="$(basename "$skill_dir")"
    WANTED["$skill_name"]=1
    link="${SKILLS_DIR}/${skill_name}"
    if [ -L "$link" ]; then
        target="$(readlink "$link" || true)"
        case "$target" in
            "${KB_DIR}/agent-skills/"*)
                ln -sfn "$skill_dir" "$link"
                ;;
            *)
                echo "sbxn: skipping skill ${skill_name}: conflicting symlink at ${link}" >&2
                ;;
        esac
    elif [ -e "$link" ]; then
        echo "sbxn: skipping skill ${skill_name}: conflicting path at ${link}" >&2
    else
        ln -s "$skill_dir" "$link"
    fi
done < <(find "${KB_DIR}/agent-skills" -mindepth 2 -maxdepth 3 -type f -name SKILL.md | sort)

for link in "$SKILLS_DIR"/*; do
    [ -L "$link" ] || continue
    target="$(readlink "$link" || true)"
    case "$target" in
        "${KB_DIR}/agent-skills/"*)
            skill_name="$(basename "$link")"
            if [ -z "${WANTED[$skill_name]:-}" ]; then
                rm -f "$link"
            fi
            ;;
    esac
done
