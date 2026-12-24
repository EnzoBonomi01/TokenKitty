#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

usage() {
  cat <<'EOF'
Usage: scripts/test-isolated.sh [PROFILE...] [OPTIONS]

Profiles (combinable; defaults to --all when none is specified):
  --all             Run --portable, --windows-check, --windows-build, --windows-test, and --macos-check
  --portable        Linux fmt + clippy + workspace unit tests (tokenkitty-core & portable app tests)
  --windows-check   Cross-target clippy for x86_64-pc-windows-gnu (checks all #[cfg(windows)] code)
  --windows-build   Cross-compile and link tokenkitty.exe via mingw-w64
  --windows-test    Run all workspace unit tests (including #[cfg(windows)]) via headless wine64
  --macos-check     Cross-target clippy for aarch64-apple-darwin (type-checks all macOS code; no link, no run)

Options:
  --test-filter STR Pass a filter string to cargo test (e.g. --test-filter agy)
  --fresh           Skip the Docker-managed Cargo target cache volume (clean-room compile)
  --rebuild-image   Rebuild the disposable Docker harness image without Docker layer cache
  --clean-cache     Remove Docker target cache volumes created by this harness and exit
  -h, --help        Show this help

Security model:
  - Streams only working repository sources via git ls-files | tar (no host checkout or $HOME bind mounts)
  - Executes every container with --rm --network=none --user 65534:65534 --cap-drop=ALL --security-opt=no-new-privileges
EOF
}

run_portable=0
run_win_check=0
run_win_build=0
run_win_test=0
run_mac_check=0
use_cache=1
rebuild_image=0
clean_cache=0
test_filter=""
any_profile=0

while (($# > 0)); do
  case "$1" in
    --all)
      run_portable=1
      run_win_check=1
      run_win_build=1
      run_win_test=1
      run_mac_check=1
      any_profile=1
      ;;
    --portable)
      run_portable=1
      any_profile=1
      ;;
    --windows-check)
      run_win_check=1
      any_profile=1
      ;;
    --windows-build)
      run_win_build=1
      any_profile=1
      ;;
    --windows-test)
      run_win_test=1
      any_profile=1
      ;;
    --macos-check)
      run_mac_check=1
      any_profile=1
      ;;
    --test-filter)
      shift
      if (($# == 0)); then
        echo "error: --test-filter requires a value" >&2
        exit 2
      fi
      test_filter="$1"
      ;;
    --fresh)
      use_cache=0
      ;;
    --rebuild-image)
      rebuild_image=1
      ;;
    --clean-cache)
      clean_cache=1
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
  shift
done

if ((any_profile == 0 && clean_cache == 0)); then
  run_portable=1
  run_win_check=1
  run_win_build=1
  run_win_test=1
  run_mac_check=1
fi

# Resolve Docker context safely without touching WSL production daemons on Windows.
unset DOCKER_HOST DOCKER_CONTEXT
if [[ -n "${TOKENKITTY_DOCKER_CONTEXT:-}" ]]; then
  context="$TOKENKITTY_DOCKER_CONTEXT"
elif [[ "$OSTYPE" == msys* || "$OSTYPE" == cygwin* ]]; then
  context=desktop-linux
else
  context=default
fi

docker_cmd() {
  MSYS_NO_PATHCONV=1 docker --context "$context" "$@"
}

if ((clean_cache == 1)); then
  vols="$(docker_cmd volume ls --filter 'name=^tokenkitty-harness-target-' -q)"
  if [[ -n "$vols" ]]; then
    # shellcheck disable=SC2086
    docker_cmd volume rm $vols
  else
    echo "No tokenkitty-harness target cache volumes found."
  fi
  exit 0
fi

if ! docker_cmd info >/dev/null 2>&1; then
  echo "error: Docker daemon is not reachable on context '$context'." >&2
  echo "Start Docker Desktop (Linux container mode) and retry." >&2
  exit 1
fi

dockerfile="${HARNESS_DOCKERFILE:-docker/test-harness.Dockerfile}"
stage="base"
if ((run_win_test == 1)); then
  stage="wine"
fi

# Hash manifests + harness files so the image rebuilds automatically when dependencies change.
hash_tool="sha256sum"
if ! command -v sha256sum >/dev/null 2>&1; then
  hash_tool="shasum -a 256"
fi

manifest_files=(
  "$dockerfile"
  "docker/wine-runner.sh"
  "Cargo.toml"
  "Cargo.lock"
  ".cargo/config.toml"
  "crates/tokenkitty-core/Cargo.toml"
  "crates/tokenkitty-app/Cargo.toml"
)

# Normalize CRLF so Windows and Linux produce identical image hashes.
harness_hash="$(
  for f in "${manifest_files[@]}"; do
    printf '=== %s ===\n' "$f"
    tr -d '\r' < "$f"
  done | $hash_tool | awk '{print substr($1, 1, 12)}'
)"

image="${HARNESS_IMAGE:-tokenkitty-test-harness:${stage}-${harness_hash}}"
cache_volume="tokenkitty-harness-target-${harness_hash}"

if [[ -z "${HARNESS_IMAGE:-}" ]]; then
  if ((rebuild_image == 1)) || ! docker_cmd image inspect "$image" >/dev/null 2>&1; then
    echo "[harness] Building image $image (stage=$stage, context=$context)..." >&2
    build_args=(build --target "$stage" -t "$image" -f "$dockerfile")
    if ((rebuild_image == 1)); then
      build_args+=(--no-cache)
    fi
    # Stream ONLY manifests and Dockerfile into docker build (no checkout bind mount or $HOME).
    tar -cf - "${manifest_files[@]}" | docker_cmd "${build_args[@]}" -
  fi
fi

# Build container run arguments preserving the strict non-root, no-network, no-bind-mount security model.
run_args=(
  run --rm -i
  --network=none
  --user 65534:65534
  --cap-drop=ALL
  --security-opt=no-new-privileges
  -e HOME=/tmp/home
  -e CARGO_HOME=/opt/cargo
  -e CARGO_TARGET_DIR=/tmp/target
  -e RUN_PORTABLE="$run_portable"
  -e RUN_WIN_CHECK="$run_win_check"
  -e RUN_WIN_BUILD="$run_win_build"
  -e RUN_WIN_TEST="$run_win_test"
  -e RUN_MAC_CHECK="$run_mac_check"
  -e TEST_FILTER="$test_filter"
  -w /tmp
)

if ((use_cache == 1)); then
  run_args+=(--mount "type=volume,source=${cache_volume},target=/tmp/target")
fi

container_script='
set -eu
mkdir -p /tmp/home /tmp/work
cd /tmp/work
tar -xf -

filter_args=""
if [ -n "${TEST_FILTER:-}" ]; then
  filter_args="$TEST_FILTER"
fi

if [ "$RUN_PORTABLE" = "1" ]; then
  echo "=== [1/5] Portable: cargo fmt --all -- --check ==="
  cargo fmt --all -- --check
  echo "=== [1/5] Portable: cargo clippy (tokenkitty-core, Linux) ==="
  cargo clippy -p tokenkitty-core --all-targets --locked --offline -- -D warnings
  echo "=== [1/5] Portable: cargo test (workspace, Linux) ==="
  if [ -n "$filter_args" ]; then
    cargo test --workspace --locked --offline -- "$filter_args"
  else
    cargo test --workspace --locked --offline
  fi
fi

if [ "$RUN_WIN_CHECK" = "1" ]; then
  echo "=== [2/5] Windows cross-check: cargo clippy (x86_64-pc-windows-gnu) ==="
  cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu --locked --offline -- -D warnings
fi

if [ "$RUN_WIN_BUILD" = "1" ]; then
  echo "=== [3/5] Windows cross-build: cargo build (x86_64-pc-windows-gnu) ==="
  cargo build --workspace --target x86_64-pc-windows-gnu --locked --offline
  exe="/tmp/target/x86_64-pc-windows-gnu/debug/tokenkitty.exe"
  test -s "$exe"
  ls -lh "$exe"
fi

if [ "$RUN_WIN_TEST" = "1" ]; then
  echo "=== [4/5] Windows unit tests via headless wine64 (x86_64-pc-windows-gnu) ==="
  if [ -n "$filter_args" ]; then
    cargo test --workspace --target x86_64-pc-windows-gnu --locked --offline -- "$filter_args"
  else
    cargo test --workspace --target x86_64-pc-windows-gnu --locked --offline
  fi
fi

if [ "$RUN_MAC_CHECK" = "1" ]; then
  echo "=== [5/5] macOS cross-check: cargo clippy (aarch64-apple-darwin) ==="
  cargo clippy --workspace --all-targets --target aarch64-apple-darwin --locked --offline -- -D warnings
fi
'

# Stream working sources (including new untracked Rust files) without bind-mounting the checkout.
git ls-files -z --cached --others --exclude-standard -- \
  Cargo.toml Cargo.lock .cargo/config.toml 'crates/*/Cargo.toml' \
  'crates/*.rs' crates/tokenkitty-app/src/install-agy.ps1 crates/tokenkitty-app/src/install-agy.sh |
  tar -cf - --null --no-recursion -T - |
  docker_cmd "${run_args[@]}" "$image" sh -ec "$container_script"
