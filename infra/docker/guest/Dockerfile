# Stage 1: build static musl sandboxd binary (zero C dependencies)
FROM rust:1.85-alpine AS builder
WORKDIR /src
RUN rustup target add x86_64-unknown-linux-musl
COPY Cargo.toml Cargo.lock ./
COPY crates/orcinus-core crates/orcinus-core
COPY crates/orcinus-sandbox crates/orcinus-sandbox
COPY crates/orcinus-guest crates/orcinus-guest
# Only guest-relevant workspace members are needed when building standalone image
RUN cargo build --release -p orcinus-guest --target x86_64-unknown-linux-musl --manifest-path crates/orcinus-guest/Cargo.toml

# Stage 2: minimal non-root rootfs (Xvfb/Chromium deferred stub for S1 exit)
FROM alpine:3.21
RUN adduser -D -u 65534 -g 65534 sandbox \
    && mkdir -p /workspace /run/orcinus-chan \
    && chown 65534:65534 /workspace /run/orcinus-chan
COPY --from=builder /src/target/x86_64-unknown-linux-musl/release/sandboxd /usr/local/bin/sandboxd
USER 65534:65534
WORKDIR /workspace
ENTRYPOINT ["/usr/local/bin/sandboxd"]
