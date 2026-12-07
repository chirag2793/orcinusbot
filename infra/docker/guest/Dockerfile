# The sandbox guest. `scripts/build-guest-image.sh` builds the static binary first and uses
# only its folder as the build context. There is no display or browser yet.
FROM alpine:3.21
RUN mkdir -p /workspace /run/orcinus-chan
COPY sandboxd /usr/local/bin/sandboxd
USER 65534:65534
# The terminal shell starts in $HOME.
ENV HOME=/workspace
WORKDIR /workspace
ENTRYPOINT ["/usr/local/bin/sandboxd"]
