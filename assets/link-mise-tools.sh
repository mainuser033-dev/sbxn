#!/bin/sh
set -eu

LINK_DIR=/usr/local/bin
STATE_DIR=/opt/sbxn/mise-links
mkdir -p "$STATE_DIR"

names="$(mise bin-paths --bin-names 2>/dev/null || true)"
printf '%s\n' "$names" | while IFS= read -r name; do
  [ -n "${name:-}" ] || continue
  case "${name}" in
    */*|.*)
      echo "sbxn: skipping unsafe tool name: ${name}" >&2
      continue
      ;;
  esac
  path="$(mise which "${name}" 2>/dev/null || true)"
  [ -n "${path}" ] || continue
  if [ -f "${STATE_DIR}/${name}" ]; then
    rm -f "${LINK_DIR}/${name}"
  elif [ -e "${LINK_DIR}/${name}" ] || [ -L "${LINK_DIR}/${name}" ]; then
    echo "sbxn: keeping existing ${LINK_DIR}/${name}" >&2
    continue
  fi
  ln -s "${path}" "${LINK_DIR}/${name}"
  : > "${STATE_DIR}/${name}"
done
