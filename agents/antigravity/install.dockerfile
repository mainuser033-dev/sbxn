RUN mkdir -p /tmp/agy-install \
    && curl -fsSL https://antigravity.google/cli/install.sh | HOME=/tmp/agy-install bash -s -- --dir /usr/local/bin \
    && rm -rf /tmp/agy-install \
    && test -x /usr/local/bin/agy
