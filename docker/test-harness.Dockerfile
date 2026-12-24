# syntax=docker/dockerfile:1

# Disposable verification harness for TokenKitty.
# Build context contains ONLY manifests, Cargo.lock and docker/ files (never host $HOME or full repo).
# Runtime containers execute with:
#   --rm --network=none --user 65534:65534 --cap-drop=ALL --security-opt=no-new-privileges

FROM rust:1-slim-trixie AS base

ENV DEBIAN_FRONTEND=noninteractive \
    CARGO_HOME=/opt/cargo \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-win32 \
    RUST_BACKTRACE=1

RUN apt-get update && apt-get install -y --no-install-recommends \
      gcc-mingw-w64-x86-64-win32 \
    && rm -rf /var/lib/apt/lists/*

RUN rustup component add rustfmt clippy \
    && rustup target add x86_64-pc-windows-gnu aarch64-apple-darwin

# Pre-fetch all locked crates (Linux, Windows and macOS targets) so runtime containers run --network=none.
WORKDIR /tmp/prefetch
COPY Cargo.toml Cargo.lock ./
COPY .cargo/config.toml .cargo/config.toml
COPY crates/tokenkitty-core/Cargo.toml crates/tokenkitty-core/Cargo.toml
COPY crates/tokenkitty-app/Cargo.toml crates/tokenkitty-app/Cargo.toml

RUN mkdir -p crates/tokenkitty-core/src crates/tokenkitty-app/src \
    && printf 'pub fn _prefetch() {}\n' > crates/tokenkitty-core/src/lib.rs \
    && printf 'fn main() {}\n' > crates/tokenkitty-app/src/main.rs \
    && cargo fetch --locked \
    && rm -rf /tmp/prefetch

# Prepare non-root writable directories (Docker propagates mountpoint ownership to new named volumes).
RUN mkdir -p /tmp/target /tmp/home \
    && chown -R 65534:65534 /opt/cargo /tmp/target /tmp/home

WORKDIR /tmp

# Optional stage with headless 64-bit Wine (Debian Trixie ships Wine 10+, with bcryptprimitives.dll
# required by Rust's x86_64-pc-windows-gnu std::collections::HashMap ProcessPrng).
FROM base AS wine

RUN apt-get update && apt-get install -y --no-install-recommends \
      wine64 \
    && rm -rf /var/lib/apt/lists/*

COPY docker/wine-runner.sh /usr/local/bin/wine-runner.sh
RUN chmod 0755 /usr/local/bin/wine-runner.sh

ENV PATH="/usr/lib/wine:${PATH}" \
    WINEARCH=win64 \
    WINEPREFIX=/opt/wine-prefix \
    WINEDEBUG=-all \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=/usr/local/bin/wine-runner.sh

# Pre-initialize a clean headless Wine prefix owned by 65534:65534 to eliminate cold-start delay per run.
RUN mkdir -p /opt/wine-prefix /tmp/xdg \
    && chown -R 65534:65534 /opt/wine-prefix /tmp/xdg \
    && su -s /bin/sh nobody -c 'PATH="/usr/lib/wine:$PATH" HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg WINEARCH=win64 WINEPREFIX=/opt/wine-prefix WINEDEBUG=-all wine64 wineboot --init && /usr/lib/wine/wineserver -w'

WORKDIR /tmp
