FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    LC_ALL=C.UTF-8

RUN apt-get update && apt-get install -y --no-install-recommends \
    git curl wget ca-certificates unzip tar \
    ripgrep fd-find jq file procps \
    python3 python3-pip \
    && rm -rf /var/lib/apt/lists/*

RUN usermod -l agent033 -d /home/agent033 -m ubuntu \
    && groupmod -n agent033 ubuntu \
    && mkdir -p /agent-state /workspace \
    && chown -R agent033:agent033 /agent-state /workspace

RUN curl -fsSL https://opencode.ai | bash -s -- --no-modify-path \
    && mv /root/.opencode/bin/opencode /usr/local/bin/opencode \
    && rm -rf /root/.opencode

COPY entrypoint.sh /usr/local/bin/entrypoint.sh
RUN chmod +x /usr/local/bin/entrypoint.sh

USER agent033
WORKDIR /workspace

ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
CMD ["bash"]

