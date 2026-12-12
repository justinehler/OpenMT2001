# Multi-stage build for the opt-in OpenMT2001 online services
# (openmt2001-directory and openmt2001-relay).
#
# Build from the repository root:
#   docker build -f deploy/online-services/Dockerfile -t openmt2001-online-services .

FROM rust:1.99-slim-bookworm AS builder

WORKDIR /build
COPY crates/online-services/Cargo.toml ./Cargo.toml
COPY crates/online-services/src ./src

RUN cargo build --release --bin openmt2001-directory --bin openmt2001-relay

FROM debian:bookworm-slim AS runtime

RUN useradd --system --uid 10001 --no-create-home openmt

COPY --from=builder /build/target/release/openmt2001-directory /usr/local/bin/openmt2001-directory
COPY --from=builder /build/target/release/openmt2001-relay /usr/local/bin/openmt2001-relay

USER openmt

EXPOSE 8080 2312

ENTRYPOINT ["/usr/local/bin/openmt2001-directory"]
