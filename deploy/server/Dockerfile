# Multi-stage build for the OpenMT2001 headless dedicated multiplayer server.
# Builds only `openmt-headless` (no GPU, windowing, or audio dependencies).
#
# Build from the repository root:
#   docker build -f deploy/server/Dockerfile -t openmt2001-server .
#
# Run with your own original game data mounted read-only at /data:
#   docker run --rm -it \
#     -p 2310:2310/tcp -p 2311:2311/udp \
#     -v /path/to/your/game-data:/data:ro \
#     -v /path/to/server.toml:/config/server.toml:ro \
#     openmt2001-server

ARG RUST_IMAGE=rust:1-bookworm
FROM ${RUST_IMAGE} AS builder

WORKDIR /src

COPY Cargo.toml Cargo.lock build.rs ./
COPY crates ./crates
COPY src ./src
COPY third_party ./third_party

RUN cargo build --release --locked -p openmt-headless --bin headless

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 openmt \
    && useradd --uid 10001 --gid 10001 --home-dir /nonexistent --shell /usr/sbin/nologin openmt \
    && mkdir -p /data /config \
    && chown -R openmt:openmt /config

COPY --from=builder /src/target/release/headless /usr/local/bin/openmt-headless
COPY deploy/server/server.example.toml /config/server.toml

EXPOSE 2310/tcp
EXPOSE 2311/udp

VOLUME ["/data", "/config"]

USER openmt
STOPSIGNAL SIGTERM

ENTRYPOINT ["/usr/local/bin/openmt-headless", "server"]
CMD ["--config", "/config/server.toml", "--data-dir", "/data"]
