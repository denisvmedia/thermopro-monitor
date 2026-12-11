# syntax=docker/dockerfile:1
# Build: the Rust toolchain with libdbus for BlueZ (bluer).
FROM rust:1-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS build
RUN apt-get update && apt-get install -y --no-install-recommends libdbus-1-dev pkg-config && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY core core
# The workspace lists ffi/, the Mac app's bridge: cargo reads its manifest
# even though the server does not build it.
COPY ffi ffi
COPY web web
# The core holds the example flat.
COPY examples/config.json examples/config.json
ARG FEATURES=""
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --release --locked --features "$FEATURES" && cp target/release/thermopro-monitor /thermopro-monitor

# Run: Debian slim with libdbus only, as a non-root user. The process talks
# to the host's bluetoothd over the system D-Bus socket, mounted at
# /run/dbus/system_bus_socket.
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
RUN apt-get update && apt-get install -y --no-install-recommends libdbus-1-3 ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /thermopro-monitor /usr/local/bin/thermopro-monitor
USER 65532:65532
WORKDIR /data
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/thermopro-monitor"]
