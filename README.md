# Typeon

Open-source Vietnamese input method written in Rust, built for developers: it does not break code or terminal commands, uses no network and never logs keystrokes.

- Phase 1: Windows (MVP + 1.0 core features implemented)
- Phase 2: Linux (`fcitx5`, planned)

## Layout

| Path | Purpose |
|---|---|
| `crates/engine` (`ime-engine`) | Syllable model, Telex/VNI, tone placement, 3-state spell check, exception dictionary; zero internal deps, no `unsafe` |
| `crates/core` (`ime-core`) | Typing session, V/E hotkeys, per-app rules, macros (`FR-12`), 1-word bypass (`FR-16`); OS-independent, no `unsafe` |
| `crates/config` (`ime-config`) | Atomic TOML/text persistence (`config.toml`, `macros.toml`, `exceptions.txt`, `state.toml`), portable mode; no `unsafe` |
| `crates/platform-windows` (`ime-platform-windows`) | Win32 keyboard/mouse/focus hooks, `SendInput` output strategies, clipboard paste, off-thread password probe, system tray, autostart, single-instance mutex |
| `crates/app` (`ime-app` / `typeon.exe`) | Windows desktop tray application |
| `crates/ffi` (`ime-ffi`) | C ABI for C/C++ adapters (Phase 2) |
| `platform-linux/` | `fcitx5` addon (Phase 2, empty for now) |

## Development setup (Windows)

```powershell
powershell -ExecutionPolicy Bypass -File scripts/setup.ps1
```

## Build and run (Windows)

```powershell
cargo build --release -p ime-app
.\target\release\typeon.exe
```

## Packaging a local release (Windows)

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1 -Version v1.0.0
```

The ZIP archive, `typeon.exe`, and `SHA256SUMS.txt` are written to `dist\<Version>\`.


## Hotkeys

- `Ctrl+Shift` (default) or `Alt+Z` (configurable in `config.toml`): toggle between Vietnamese and English mode for the current application.
- `` Alt+` `` (in Vietnamese mode): temporarily bypass Vietnamese transformation for the current word (`FR-16`) — restores already-transformed characters to raw keystrokes and passes through until the next word boundary.

## Configuration files

Stored in `%APPDATA%\Typeon\` by default, or next to `typeon.exe` in **portable mode** (when `config.toml` or `portable.flag` exists beside the executable):

- `config.toml`: general preferences (`input_method`, `tone_style`, `toggle_hotkey`, `autostart`), `[typing]` (`spell_check`, `restore_invalid`, `macro_enabled`, `macro_in_english_mode`), and `[[apps]]` rules (`process`, `excluded`, `mode`, `output_strategy = "backspace" | "autocomplete_fix" | "shift_left"`).
- `macros.toml`: `[macros]` table mapping keywords to expansions (case-adapting, multiline supported).
- `exceptions.txt`: custom spell-check exception words (one per line, e.g. `Đắk`, `Lắk`).
- `state.toml`: remembered per-application V/E mode.

## Known limitations

- **Password field detection:** Typeon probes Win32 `ES_PASSWORD` and `EM_GETPASSWORDCHAR` asynchronously on a background thread and disables transformation/buffering when detected. Custom-drawn controls or Chromium/Electron web password fields that do not expose Win32 Edit styles may not be detected automatically; use `Ctrl+Shift` (or per-app rules) if needed.
- **Elevated (Administrator) applications:** Windows UIPI prevents a standard-privilege hook from sending input into elevated windows unless Typeon runs with matching elevation.
- **Address bars & inline autocomplete (Chrome, Edge, Excel):** Inline autocomplete selections can interfere with plain Backspace replacement; add an `[[apps]]` rule with `output_strategy = "autocomplete_fix"` for `chrome.exe`, `msedge.exe`, or `EXCEL.EXE`.
- **English words that are valid Vietnamese syllables:** In Vietnamese mode, Telex words such as `test` (`tét`), `Rust` (`Rút`), `mix` (`mĩ`), `six` (`sĩ`), or `see` (`sê`) form valid Vietnamese syllables. Mark terminals as `excluded = true` in `config.toml` or press `` Alt+` `` to bypass a single word.
- **Macro keywords & configuration reload:** Macro lookup checks transformed text and falls back to raw keystrokes when needed. Manual edits to `config.toml`, `macros.toml`, or `exceptions.txt` take effect after restarting Typeon.
- **Keyboard layout & other IMEs:** Virtual-key mapping targets the standard US layout. Disable Windows' built-in Vietnamese IME and other hook-based IMEs (UniKey/EVKey/OpenKey) while using Typeon.

## Uninstalling

1. Right-click the Typeon tray icon, uncheck **Start with Windows**, then click **Exit Typeon** (or remove the `Typeon` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
2. Delete `typeon.exe` and (if not using portable mode) `%APPDATA%\Typeon\`.

## Checks

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

## License

Dual-licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
