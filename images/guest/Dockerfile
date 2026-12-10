FROM alpine:3.21

RUN addgroup -g 65534 -S uggla || true \
    && adduser -u 65534 -G uggla -S -D -H uggla || true

COPY target/x86_64-unknown-linux-musl/release/uggla-guest /usr/local/bin/uggla-guest
COPY images/guest/wsl.conf /etc/wsl.conf

RUN chmod 0755 /usr/local/bin/uggla-guest \
    && chmod 0644 /etc/wsl.conf \
    && mkdir -p /workspace /run/uggla-chan \
    && chown 65534:65534 /workspace

USER 65534:65534
WORKDIR /workspace
ENTRYPOINT ["/usr/local/bin/uggla-guest"]
