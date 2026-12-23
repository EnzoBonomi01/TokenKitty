# TokenKitty

A pixel-art cat that walks on the Windows taskbar and shows how much of your
Claude, Codex and Antigravity usage limits is left. It gets tired as usage goes
up and falls asleep when a limit runs out. Windows only, written in Rust.

## Layout

- `crates/tokenkitty-core`: platform-free logic. Cat behavior and states
  (`behavior.rs`), breeds and coat colors (`breed.rs`), 64×64 sprites
  (`sprite.rs`, with generated pixel data in `sprites_data.rs`), user config
  (`config.rs`) and usage parsing and tiredness levels (`usage.rs`).
- `crates/tokenkitty-app`: the `tokenkitty.exe` binary. Win32 windows and
  Direct2D drawing (`win32.rs`, `ui.rs`, `popup.rs`, `welcome.rs`,
  `customize.rs`, `provider_window.rs`), tray icon and autostart (`tray.rs`),
  monitor geometry (`monitor.rs`) and the usage collectors for each provider
  (`collectors.rs`, `agy.rs`, `install-agy.ps1`).
- `docker/test-harness.Dockerfile`, `docker/wine-runner.sh`,
  `scripts/test-isolated.sh` and `scripts/test-isolated.ps1`: disposable Docker
  verification harness (Linux + `mingw-w64` cross-compile + headless `wine64`).

## Rules

- Keep Windows API calls in `tokenkitty-app`. `tokenkitty-core` stays testable
  on any platform.
- `sprites_data.rs` is generated from the Figma design. Do not hand-edit the
  pixel spans.
- Credentials read by the collectors (for example the Claude OAuth token) are
  sent only to the provider's own API. Never log, store or copy them.
- Tests use synthetic usage data, never real account output.
- For a bug, add a failing test first when the logic lives in `tokenkitty-core`.

## Verification & Disposable Containers (Primary Path)

Run local verification through the disposable Docker harness (Docker Desktop in
Linux container mode). No host `cargo`, `link.exe` or MinGW install is required:

```powershell
# PowerShell (default = --all: portable + windows-check + windows-build + windows-test)
.\scripts\test-isolated.ps1 --all
.\scripts\test-isolated.ps1 --portable
.\scripts\test-isolated.ps1 --windows-check --windows-build
.\scripts\test-isolated.ps1 --windows-test --test-filter agy
.\scripts\test-isolated.ps1 --fresh --all        # clean-room build without target cache volume
.\scripts\test-isolated.ps1 --clean-cache        # remove harness Docker cache volumes
```

From Git Bash / Linux / macOS, call `bash scripts/test-isolated.sh` with the
same flags (never Windows `System32\bash.exe`).

### Container Autonomy & Security Boundaries

When the host toolchain is incomplete or a check needs extra system build/test
tools, agents are authorized and expected to run, parameterize or extend
disposable containers (`docker/test-harness.Dockerfile`, `HARNESS_DOCKERFILE`,
`HARNESS_IMAGE`, `TOKENKITTY_DOCKER_CONTEXT`) instead of leaving build/unit
checks pending. Every container MUST keep these boundaries:

- Stream repository files only (`git ls-files | tar`); never bind-mount the
  checkout or host `$HOME` (build caches may use Docker-managed named volumes).
- Run with `--rm`, `--network=none` during code/test execution (pre-fetch locked
  crates at image build time), non-root (`--user 65534:65534`), `--cap-drop=ALL`
  and `--security-opt=no-new-privileges`.
- Never use the contributor's desktop, keyboard, mouse or signed-in accounts.
- Never use Wine or containers to validate native GUI rendering. Test native UI
  (`--demo`, Win32/Direct2D/DWM/taskbar) **only** in a disposable Windows VM
  with a clean user profile, capturing only the app window. If that VM is
  unavailable, report native UI verification as pending and do not retry on host.

### Check Reporting Tiers

Always report verification results split explicitly into these four tiers:

1. **Portable checks (disposable Linux container):** `cargo fmt --check`,
   `cargo clippy -p tokenkitty-core`, portable workspace tests (`--portable`).
2. **Windows cross-checks, build & unit tests (disposable container):**
   `x86_64-pc-windows-gnu` `clippy` (`--windows-check`), `mingw-w64` link of
   `tokenkitty.exe` (`--windows-build`), and non-graphical `#[cfg(windows)]`
   unit tests via headless `wine64` (`--windows-test`).
3. **Native Windows MSVC checks (CI `windows-latest` or native MSVC VM/host):**
   `cargo fmt`, `clippy`, `test`, and `build` on `x86_64-pc-windows-msvc`
   (including `+crt-static` linking).
4. **Native UI visual verification:** disposable Windows VM with clean profile
   (`--demo`, Win32/Direct2D/DWM/taskbar).
