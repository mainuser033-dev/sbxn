RUN installer="$(mktemp)" \
    && (curl -fsSL https://chatgpt.com/codex/install.sh -o "$installer" \
        || curl -fsSL https://raw.githubusercontent.com/openai/codex/main/scripts/install/install.sh -o "$installer") \
    && CODEX_INSTALL_DIR=/usr/local/bin CODEX_HOME=/opt/codex CODEX_NON_INTERACTIVE=1 sh "$installer" \
    && rm -f "$installer" \
    && CODEX_HOME=/opt/codex /usr/local/bin/codex --version
