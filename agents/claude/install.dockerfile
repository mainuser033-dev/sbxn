RUN mkdir -p /tmp/claude-install \
    && cd /tmp \
    && curl -fsSL https://claude.ai/install.sh | HOME=/tmp/claude-install DISABLE_AUTOUPDATER=1 bash -s -- stable \
    && cp -L /tmp/claude-install/.local/bin/claude /usr/local/bin/claude \
    && chmod 755 /usr/local/bin/claude \
    && HOME=/tmp/claude-install DISABLE_AUTOUPDATER=1 /usr/local/bin/claude --version \
    && rm -rf /tmp/claude-install
