#!/usr/bin/env bash
set -euo pipefail

KB_ENABLED="${SBXN_KB_ENABLED:-0}"
KB_DIR="${SBXN_KB_DIR:-/opt/sbxn/kb}"
BEGIN_MARKER="<!-- sbxn:knowledge-base:begin -->"
END_MARKER="<!-- sbxn:knowledge-base:end -->"

ANTIGRAVITY_DIR="${HOME}/.gemini"
INSTRUCTIONS_FILE="${ANTIGRAVITY_DIR}/AGENTS.md"
SKILLS_DIR="${ANTIGRAVITY_DIR}/config/skills"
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

if [ "$KB_ENABLED" != "1" ]; then
    strip_managed_block "$INSTRUCTIONS_FILE"
    if [ -f "$INSTRUCTIONS_FILE" ] && [ ! -s "$INSTRUCTIONS_FILE" ]; then
        rm -f "$INSTRUCTIONS_FILE"
    fi
    remove_managed_skills
    exit 0
fi

CORE_FILE="${MEMORY_DIR}/00-core.md"
if [ ! -f "$CORE_FILE" ]; then
    echo "sbxn: knowledge base is enabled but ${CORE_FILE} is missing" >&2
    exit 1
fi

mkdir -p "$ANTIGRAVITY_DIR" "$SKILLS_DIR"

strip_managed_block "$INSTRUCTIONS_FILE"
USER_CONTENT_FILE="${INSTRUCTIONS_FILE}.sbxn-user"
if [ -f "$INSTRUCTIONS_FILE" ]; then
    cp "$INSTRUCTIONS_FILE" "$USER_CONTENT_FILE"
else
    : > "$USER_CONTENT_FILE"
fi

TMP_FILE="${INSTRUCTIONS_FILE}.sbxn-tmp"
{
    printf '%s\n' "$BEGIN_MARKER"
    printf 'Personal memory. Topic directory: `%s/`. Read topics on triggers from the core.\n\n' "$MEMORY_DIR"
    cat "$CORE_FILE"
    printf '\n%s\n' "$END_MARKER"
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
