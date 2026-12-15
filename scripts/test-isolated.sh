#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

unset DOCKER_HOST DOCKER_CONTEXT
context=default
if [[ "$OSTYPE" == msys* || "$OSTYPE" == cygwin* ]]; then
  context=desktop-linux
fi

# Stream the working sources, including new Rust files, without mounting the checkout.
git ls-files -z --cached --others --exclude-standard -- \
  Cargo.toml Cargo.lock .cargo/config.toml 'crates/*/Cargo.toml' \
  'crates/*.rs' crates/tokenkitty-app/src/install-agy.ps1 |
  tar -cf - --null --no-recursion -T - |
  MSYS_NO_PATHCONV=1 docker --context "$context" run --rm -i \
    --user 65534:65534 --cap-drop=ALL --security-opt=no-new-privileges \
    -e HOME=/tmp -e CARGO_HOME=/tmp/cargo -w /tmp rust:1-slim-bookworm \
    sh -ec 'mkdir work; cd work; tar -xf -; exec cargo test --workspace --locked'
