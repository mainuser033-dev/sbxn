RUN curl -fsSL https://opencode.ai/v2/install | HOME=/tmp/opencode-install bash -s -- --no-modify-path \
    && mv /tmp/opencode-install/.opencode/bin/opencode /usr/local/bin/opencode \
    && rm -rf /tmp/opencode-install
