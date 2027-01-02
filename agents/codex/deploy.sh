#!/usr/bin/env bash
set -euo pipefail

KB_ENABLED="${SBXN_KB_ENABLED:-0}"
KB_DIR="${SBXN_KB_DIR:-/opt/sbxn/kb}"
BEGIN_MARKER="<!-- sbxn:knowledge-base:begin -->"
END_MARKER="<!-- sbxn:knowledge-base:end -->"
CONFIG_BEGIN_MARKER="# sbxn:knowledge-base:begin"
CONFIG_END_MARKER="# sbxn:knowledge-base:end"

CODEX_DIR="${CODEX_HOME:-$HOME/.codex}"
AGENTS_FILE="${CODEX_DIR}/AGENTS.md"
OVERRIDE_FILE="${CODEX_DIR}/AGENTS.override.md"
CONFIG_FILE="${CODEX_DIR}/config.toml"
SKILLS_DIR="${HOME}/.agents/skills"
MEMORY_DIR="${KB_DIR}/agent-memory"

strip_managed_block() {
    local file="$1" begin="$2" end="$3"
    [ -f "$file" ] || return 0
    local tmp="${file}.sbxn-tmp"
    awk -v begin="$begin" -v end="$end" '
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

merge_skill_descriptions_config() {
    local input="$CONFIG_FILE"
    local empty_input=""
    if [ ! -f "$input" ]; then
        empty_input="${CONFIG_FILE}.sbxn-empty"
        : > "$empty_input"
        input="$empty_input"
    fi

    local tmp="${CONFIG_FILE}.sbxn-tmp"
    local rc=0
    awk -v begin="$CONFIG_BEGIN_MARKER" -v end="$CONFIG_END_MARKER" '
        { line[NR] = $0 }
        END {
            has_features = 0
            has_key = 0
            features_start = 0
            features_end = NR
            for (i = 1; i <= NR; i++) {
                if (line[i] ~ /^[[:space:]]*\[[[:space:]]*features[[:space:]]*\][[:space:]]*(#.*)?$/) {
                    has_features = 1
                    features_start = i
                    break
                }
            }
            if (has_features) {
                for (i = features_start + 1; i <= NR; i++) {
                    if (line[i] ~ /^[[:space:]]*\[/) {
                        features_end = i - 1
                        break
                    }
                }
                for (i = features_start + 1; i <= features_end; i++) {
                    if (line[i] !~ /^[[:space:]]*#/ && line[i] ~ /omit_skill_descriptions[[:space:]]*=/) {
                        has_key = 1
                    }
                }
                if (has_key) {
                    for (i = 1; i <= NR; i++) print line[i]
                    exit 2
                }
                for (i = 1; i <= NR; i++) {
                    if (i == features_end + 1) {
                        print begin
                        print "omit_skill_descriptions = false"
                        print end
                    }
                    print line[i]
                }
                if (features_end == NR) {
                    print begin
                    print "omit_skill_descriptions = false"
                    print end
                }
            } else {
                print begin
                print "features.omit_skill_descriptions = false"
                print end
                for (i = 1; i <= NR; i++) print line[i]
            }
        }
    ' "$input" > "$tmp" || rc=$?

    if [ -n "$empty_input" ]; then
        rm -f "$empty_input"
    fi
    if [ "$rc" -eq 2 ]; then
        rm -f "$tmp"
        echo "sbxn: preserving existing [features].omit_skill_descriptions in ${CONFIG_FILE}" >&2
        return 0
    fi
    if [ "$rc" -ne 0 ]; then
        rm -f "$tmp"
        return "$rc"
    fi
    mv "$tmp" "$CONFIG_FILE"
}

if [ "$KB_ENABLED" != "1" ]; then
    strip_managed_block "$AGENTS_FILE" "$BEGIN_MARKER" "$END_MARKER"
    if [ -f "$AGENTS_FILE" ] && [ ! -s "$AGENTS_FILE" ]; then
        rm -f "$AGENTS_FILE"
    fi
    strip_managed_block "$CONFIG_FILE" "$CONFIG_BEGIN_MARKER" "$CONFIG_END_MARKER"
    if [ -f "$CONFIG_FILE" ] && [ ! -s "$CONFIG_FILE" ]; then
        rm -f "$CONFIG_FILE"
    fi
    remove_managed_skills
    exit 0
fi

CORE_FILE="${MEMORY_DIR}/00-core.md"
if [ ! -f "$CORE_FILE" ]; then
    echo "sbxn: knowledge base is enabled but ${CORE_FILE} is missing" >&2
    exit 1
fi

mkdir -p "$CODEX_DIR" "$SKILLS_DIR"
if [ -f "$OVERRIDE_FILE" ]; then
    echo "sbxn: warning: ${OVERRIDE_FILE} overrides AGENTS.md; knowledge-base instructions may not load" >&2
fi

strip_managed_block "$AGENTS_FILE" "$BEGIN_MARKER" "$END_MARKER"
USER_CONTENT_FILE="${AGENTS_FILE}.sbxn-user"
if [ -f "$AGENTS_FILE" ]; then
    cp "$AGENTS_FILE" "$USER_CONTENT_FILE"
else
    : > "$USER_CONTENT_FILE"
fi

TMP_FILE="${AGENTS_FILE}.sbxn-tmp"
{
    printf '%s\n' "$BEGIN_MARKER"
    printf 'Personal memory. Topic directory: `%s/`. Read topics on triggers from the core.\n\n' "$MEMORY_DIR"
    cat "$CORE_FILE"
    printf '\n%s\n' "$END_MARKER"
    cat "$USER_CONTENT_FILE"
} > "$TMP_FILE"
mv "$TMP_FILE" "$AGENTS_FILE"
rm -f "$USER_CONTENT_FILE"

strip_managed_block "$CONFIG_FILE" "$CONFIG_BEGIN_MARKER" "$CONFIG_END_MARKER"
merge_skill_descriptions_config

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
