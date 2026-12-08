FROM alpine:3.21

RUN addgroup -g 65534 -S orcinus || true \
    && adduser -u 65534 -G orcinus -S -D -H orcinus || true

COPY target/x86_64-unknown-linux-musl/release/orcinus-guest /usr/local/bin/orcinus-guest
COPY images/guest/wsl.conf /etc/wsl.conf

RUN chmod 0755 /usr/local/bin/orcinus-guest \
    && chmod 0644 /etc/wsl.conf \
    && mkdir -p /workspace /run/orcinus-chan \
    && chown 65534:65534 /workspace

USER 65534:65534
WORKDIR /workspace
ENTRYPOINT ["/usr/local/bin/orcinus-guest"]
