# Typeon

Open-source Vietnamese input method written in Rust, built for developers: it does not break code or terminal commands, uses no network and never logs keystrokes.

- Phase 1: Windows
- Phase 2: Linux (fcitx5)

## Layout

| Path | Purpose |
|---|---|
| `crates/engine` (`ime-engine`) | Syllable model, Telex/VNI, tone placement, spell check; zero internal deps, no `unsafe` |
| `crates/core` (`ime-core`) | Typing session, macros, app rules, charsets; OS-independent, no `unsafe` |
| `crates/ffi` (`ime-ffi`) | C ABI for C/C++ adapters |
| `crates/platform-windows` (`ime-platform-windows`) | Windows adapter |
| `platform-linux/` | fcitx5 addon (phase 2, empty for now) |
| `docs/` | Roadmap, process, technical rules |

## Development setup (Windows)

```powershell
powershell -ExecutionPolicy Bypass -File scripts/setup.ps1
```

## Checks

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

## License

Dual-licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
