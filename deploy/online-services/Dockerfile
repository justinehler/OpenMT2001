# Multi-stage build for the opt-in OpenMT2001 online services
# (openmt2001-directory and openmt2001-relay).
#
# Build from the repository root:
#   docker build -f deploy/online-services/Dockerfile -t openmt2001-online-services .

FROM rust:1.99-slim-bookworm AS builder

WORKDIR /build
# Cargo.lock belongs to the workspace, so the build needs the workspace
# manifest and every member's manifest to use it. Only this crate's sources
# are copied; --locked then builds exactly the dependency versions the
# repository pins, and fails instead of resolving newer ones.
COPY Cargo.toml Cargo.lock ./
COPY crates/frontend/Cargo.toml crates/frontend/Cargo.toml
COPY crates/game/Cargo.toml crates/game/Cargo.toml
COPY crates/headless/Cargo.toml crates/headless/Cargo.toml
COPY crates/online-services/Cargo.toml crates/online-services/Cargo.toml
COPY crates/online-services/src crates/online-services/src

RUN cargo build --locked --release -p openmt-online-services \
    --bin openmt2001-directory --bin openmt2001-relay

FROM debian:bookworm-slim AS runtime

RUN useradd --system --uid 10001 --no-create-home openmt

COPY --from=builder /build/target/release/openmt2001-directory /usr/local/bin/openmt2001-directory
COPY --from=builder /build/target/release/openmt2001-relay /usr/local/bin/openmt2001-relay

USER openmt

EXPOSE 8080 2312

ENTRYPOINT ["/usr/local/bin/openmt2001-directory"]
