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

## Rules

- Keep Windows API calls in `tokenkitty-app`. `tokenkitty-core` stays testable
  on any platform.
- `sprites_data.rs` is generated from the Figma design. Do not hand-edit the
  pixel spans.
- Credentials read by the collectors (for example the Claude OAuth token) are
  sent only to the provider's own API. Never log, store or copy them.
- Tests use synthetic usage data, never real account output.
- For a bug, add a failing test first when the logic lives in `tokenkitty-core`.

## Checks

Run these before opening a pull request. CI runs the same commands.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

Useful flags for manual testing: `--demo`, `--show-popup`, `--welcome`,
`--customize`, `--breed <breed>`.
