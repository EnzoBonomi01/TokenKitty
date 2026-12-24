# TokenKitty

A pixel-art cat that walks on the Windows taskbar or the macOS Dock and shows how
much of your Claude, Codex and Antigravity usage limits is left. It gets tired as
usage goes up and falls asleep when a limit runs out. Written in Rust.

## Layout

- `crates/tokenkitty-core`: platform-free logic. Cat behavior and states
  (`behavior.rs`), breeds and coat colors (`breed.rs`), 64×64 sprites
  (`sprite.rs`, with generated pixel data in `sprites_data.rs`), user config
  (`config.rs`) and usage parsing and tiredness levels (`usage.rs`).
- `crates/tokenkitty-app`: the `tokenkitty` binary for both systems.
  - Shared: usage collectors (`collectors.rs`, `claude.rs`, `codex.rs`,
    `agy.rs`), finding and running the providers' CLIs (`cli.rs`), background
    refresh and connections (`monitor.rs`), cat interaction (`pet.rs`), provider
    window texts (`provider_page.rs`), and the layout and hit tests of each window,
    next to its Windows drawing (`popup.rs`, `welcome.rs`, `customize.rs`).
  - Windows: Win32 windows and Direct2D drawing (`win32.rs`, `ui.rs`,
    `provider_window.rs`), tray icon and autostart (`tray.rs`),
    `install-agy.ps1`.
  - macOS: `macos/` has the AppKit app loop and menu bar icon (`mod.rs`), windows
    and drawing (`canvas.rs` and one file per window), screens, Dock, full screen
    and login item (`system.rs`) and HTTP (`http.rs`). Also `install-agy.sh` and
    `scripts/package-macos.sh`, which builds `TokenKitty.app`.
- `docker/test-harness.Dockerfile`, `docker/wine-runner.sh`,
  `scripts/test-isolated.sh` and `scripts/test-isolated.ps1`: disposable Docker
  verification harness (Linux + `mingw-w64` cross-compile + headless `wine64`).

## Rules

- Keep Windows and AppKit calls in `tokenkitty-app`. `tokenkitty-core` stays
  testable on any platform.
- On macOS, never call AppKit while the app state is borrowed, except to paint:
  AppKit may draw or call a delegate in the middle of almost any call.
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
# PowerShell (default = --all: portable + windows-check + windows-build + windows-test + macos-check)
.\scripts\test-isolated.ps1 --all
.\scripts\test-isolated.ps1 --portable
.\scripts\test-isolated.ps1 --windows-check --windows-build
.\scripts\test-isolated.ps1 --windows-test --test-filter agy
.\scripts\test-isolated.ps1 --macos-check        # type-checks the macOS code, does not link or run it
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
  (`--demo`, Win32/Direct2D/DWM/taskbar, AppKit/Dock) **only** in a disposable
  Windows or macOS VM with a clean user profile, capturing only the app window.
  A GitHub Actions macOS runner is such a VM and has a desktop session. If no VM is
  available, report native UI verification as pending and do not retry on host.

### Check Reporting Tiers

Always report verification results split explicitly into these four tiers:

1. **Portable checks (disposable Linux container):** `cargo fmt --check`,
   `cargo clippy -p tokenkitty-core`, portable workspace tests (`--portable`).
2. **Cross-checks, Windows build & unit tests (disposable container):**
   `x86_64-pc-windows-gnu` `clippy` (`--windows-check`), `mingw-w64` link of
   `tokenkitty.exe` (`--windows-build`), non-graphical `#[cfg(windows)]`
   unit tests via headless `wine64` (`--windows-test`), and
   `aarch64-apple-darwin` `clippy` (`--macos-check`).
3. **Native checks (CI, or a native VM/host):** `cargo fmt`, `clippy`, `test`, and
   `build` on `x86_64-pc-windows-msvc` (including `+crt-static` linking), and
   `clippy`, `test`, and `build` on macOS.
4. **Native UI visual verification:** disposable Windows or macOS VM with clean
   profile (`--demo`, Win32/Direct2D/DWM/taskbar, AppKit/Dock).
