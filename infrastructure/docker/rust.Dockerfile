# syntax=docker/dockerfile:1.7
# Builds one Rust binary from the workspace: --build-arg BIN=kivanta-api|kivanta-worker
ARG RUST_VERSION=1.94

FROM rust:${RUST_VERSION}-slim-bookworm AS build
ARG BIN
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p ${BIN} \
    && cp target/release/${BIN} /usr/local/bin/app

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home kivanta
COPY --from=build /usr/local/bin/app /usr/local/bin/app
USER kivanta
ENV RUST_LOG=info LOG_FORMAT=json
ENTRYPOINT ["/usr/local/bin/app"]
