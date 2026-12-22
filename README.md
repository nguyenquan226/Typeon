# Typeon

**English** | [Tiếng Việt](README.vi.md)

Typeon is an open-source Vietnamese input method written in Rust, built for developers. It keeps code and terminal commands intact with configurable per-app rules, uses zero network access, and never logs keystrokes.

[![CI](https://github.com/nguyenquan226/Typeon/actions/workflows/ci.yml/badge.svg)](https://github.com/nguyenquan226/Typeon/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/nguyenquan226/Typeon)](https://github.com/nguyenquan226/Typeon/releases) [![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue.svg)](#license) [![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078D6.svg)](#quick-start-windows)

## Highlights

- **Vietnamese typing** — Telex and VNI with Old (`hòa`, `thúy`) and New (`hoà`, `thuý`) tone placement.
- **Smart spell checking** — three-state Vietnamese spell checking, automatic English word restoration (`text`, `data`, `window`, `struct`, `async`, …), and custom exceptions in `exceptions.txt` (e.g. `Đắk`, `Lắk`).
- **Re-edit words** — use `Backspace` or the `Left`/`Right` arrow keys to edit recently committed words (introduced in `v1.1.0`).
- **Developer-friendly controls** — remembered per-app V/E mode (`state.toml`), app exclusions (`excluded = true` for terminals and IDEs), one-word bypass (`` Alt+` ``), and configurable output strategies (`backspace`, `autocomplete_fix` for Chrome/Edge/Excel inline autocomplete, `shift_left`).
- **Text expansion** — case-adapting macros (`vn` / `Vn` / `VN`), multiline and long-text clipboard paste preserving non-text clipboard contents, and raw-keystroke lookup fallback.
- **Lightweight and resilient** — a single ~1 MB Windows executable (`typeon.exe`), silent system tray with a V/E badge and persistent settings flyout, automatic hook recovery after idle/sleep/unlock, and atomic TOML writes with corrupt-config recovery (`config.toml.broken`).

## Quick Start (Windows)

Download from [GitHub Releases](https://github.com/nguyenquan226/Typeon/releases).

| Asset | Purpose |
|---|---|
| `typeon-vX.Y.Z-x86_64-pc-windows-msvc.zip` | Recommended bundle |
| `typeon.exe` | Standalone executable |
| `SHA256SUMS.txt` | Release checksums |

Verify the SHA-256 hash in PowerShell against `SHA256SUMS.txt`, substituting the downloaded version.

```powershell
Get-FileHash .\typeon-v1.1.0-x86_64-pc-windows-msvc.zip -Algorithm SHA256
```

Extract the ZIP if using the bundle, then run `typeon.exe`.

- **Standard mode** — configuration and state live in `%APPDATA%\Typeon\`.
- **Portable mode** — place `config.toml` (for example, rename `config.example.toml`) or an empty `portable.flag` beside `typeon.exe` before launching.

> [!NOTE]
> Typeon is not yet EV code-signed, so Windows SmartScreen may show a warning. After verifying SHA-256, select **More info → Run anyway**, or build from source.
> Disable Windows' built-in Vietnamese IME and other hook-based IMEs (UniKey/EVKey/OpenKey) while using Typeon.

## Hotkeys & System Tray

| Hotkey | Action |
|---|---|
| `Ctrl+Shift` (default, on release when no other key was pressed) or `Alt+Z` (configurable via `toggle_hotkey`) | Toggle Vietnamese / English mode for the active application. |
| `` Alt+` `` (Vietnamese mode) | Bypass Vietnamese transformation for the current word, restoring already-transformed characters to raw keystrokes and passing through until the next word boundary. |
| `Backspace` / `Left` / `Right` | Re-edit recently committed words without retyping the whole word. |

The tray icon displays a dynamic `V` (red) or `E` (slate) badge. Its menu includes:

- `Mode: Vietnamese (V) — Switch to E` / `Mode: English (E) — Switch to V`
- `Telex` / `VNI`
- `Old tone style (hòa, thúy)` / `New tone style (hoà, thuý)`
- `Spell check & restore English`
- `Start with Windows`
- `Reinstall hooks`
- `Exit Typeon`

Toggling settings keeps the flyout open so you can adjust multiple options in one visit.

## Configuration

Files are stored in `%APPDATA%\Typeon\` in standard mode, or beside `typeon.exe` in portable mode. See [config.example.toml](config.example.toml).

| File | Purpose |
|---|---|
| `config.toml` | General preferences, typing options, and per-app rules |
| `macros.toml` | Text-expansion dictionary |
| `exceptions.txt` | Custom spell-check exceptions |
| `state.toml` | Remembered per-app V/E mode |

### `config.toml`

Choose an output strategy per application: `backspace`, `autocomplete_fix`, or `shift_left`.

```toml
schema_version = 1

[general]
input_method = "telex"
tone_style = "old"
toggle_hotkey = "ctrl+shift"

[typing]
spell_check = true
restore_invalid = true

[[apps]]
process = "WindowsTerminal.exe"
excluded = true

[[apps]]
process = "code.exe"
mode = "english"
output_strategy = "backspace"

[[apps]]
process = "chrome.exe"
output_strategy = "autocomplete_fix"
```

### `macros.toml`

```toml
[macros]
vn = "Việt Nam"
address = "Line 1\nLine 2"
```

### `exceptions.txt`

One word per line. Lines beginning with `#` are ignored.

```text
# Place names
Đắk
Lắk
```

> [!NOTE]
> Manual edits to `config.toml`, `macros.toml`, or `exceptions.txt` take effect after restarting Typeon. Invalid configuration TOML or an unsupported `schema_version` is backed up to `config.toml.broken` and defaults are restored.

## Privacy & Security

- **Zero network access** — network-capable crates (`reqwest`, `hyper`, `tokio`, `socket2`, `rustls`, etc.) are explicitly banned in [deny.toml](deny.toml) and enforced in CI via `cargo deny check`.
- **Zero keystroke logging** — keystrokes are never written to disk or logs, including debug builds. The active word buffer stays in RAM and is cleared on window/focus change.
- **Password field protection** — Win32 password fields are detected through `ES_PASSWORD` / `EM_GETPASSWORDCHAR`, using an Edit/RichEdit fast path and off-thread probing. Detected fields lock English mode and disable buffering and macros.
- **Strict `unsafe` boundary** — `ime-engine`, `ime-core`, `ime-config`, and `ime-app` declare `#![forbid(unsafe_code)]`. Unsafe code is isolated to Win32 FFI in `ime-platform-windows` (and the future C ABI in `ime-ffi`), with `// SAFETY:` comments and `catch_unwind` around callbacks.

## Architecture & Development

Solid arrows show current dependencies. Dashed arrows show the planned Phase 2 architecture.

```mermaid
flowchart LR
    app["ime-app (typeon.exe)"] --> config["ime-config"]
    app --> core["ime-core"]
    app --> windows["ime-platform-windows"]
    config --> core
    config --> engine["ime-engine"]
    windows --> core
    windows --> engine
    core --> engine
    linux["platform-linux (fcitx5, planned)"] -.-> ffi["ime-ffi (C ABI, Phase 2)"]
    ffi -.-> core
```

| Workspace path | Crate / purpose |
|---|---|
| `crates/engine` | `ime-engine` — syllable model, Telex/VNI, tones, spell checking |
| `crates/core` | `ime-core` — OS-independent typing sessions, hotkeys, app rules, macros |
| `crates/config` | `ime-config` — atomic configuration and state persistence |
| `crates/platform-windows` | `ime-platform-windows` — Win32 hooks, output, clipboard, password detection, tray |
| `crates/app` | `ime-app` / `typeon.exe` — Windows tray application |
| `crates/ffi` | `ime-ffi` — C ABI (Phase 2) |
| `platform-linux/` | Planned `fcitx5` addon (Phase 2) |

### Prerequisites and setup

Windows x64, Visual Studio Build Tools, and Rust pinned to `1.100.1` in `rust-toolchain.toml` (edition `2024`, MSRV `1.100`). Alternatively, run the setup script.

```powershell
powershell -ExecutionPolicy Bypass -File scripts/setup.ps1
```

### Build and run

```powershell
cargo build --release -p ime-app
.\target\release\typeon.exe
```

### Checks

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

### Package a local release

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1 -Version v1.1.0
```

Outputs in `dist\<Version>\` are `typeon-<Version>-x86_64-pc-windows-msvc.zip`, `typeon.exe`, and `SHA256SUMS.txt`.

## Known Limitations

- **Browser/Electron password fields** — controls may not expose Win32 `ES_PASSWORD` styles. Use `Ctrl+Shift` or per-app rules.
- **Elevated (Administrator) windows** — Windows UIPI requires Typeon to run with matching elevation.
- **Inline autocomplete** — for address bars and spreadsheets in Chrome, Edge, or Excel, use `output_strategy = "autocomplete_fix"` as shown in `config.example.toml`.
- **English words that are valid Vietnamese syllables** — Telex can turn `test` into `tét`, `Rust` into `Rút`, `mix` into `mĩ`, `six` into `sĩ`, and `see` into `sê`. Mark terminals `excluded = true` or press `` Alt+` ``.
- **Manual configuration edits** — restart Typeon after editing. Macro lookup checks transformed text and falls back to raw keystrokes.
- **Keyboard layout and other IMEs** — Typeon targets the standard US keyboard layout. Disable Windows' built-in Vietnamese IME and other hook-based IMEs.

## Uninstalling

1. In the tray menu, uncheck **Start with Windows**, then select **Exit Typeon**. Alternatively, remove the `Typeon` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` and exit the application.
2. Delete `typeon.exe` and `%APPDATA%\Typeon\` (or the portable configuration files beside the executable).

## Roadmap

- **Phase 1 (Windows)** — released (`v1.0.0`, `v1.1.0`; see [CHANGELOG.md](CHANGELOG.md)).
- **Phase 2 (Linux)** — `fcitx5` via `ime-ffi`, planned.

## License

Dual-licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
