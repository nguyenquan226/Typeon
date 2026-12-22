# Changelog

All notable changes to Typeon are documented in this file.

## [Unreleased]

## [1.1.0] - 2026-12-22

### Added

- Re-edit recently committed words using Backspace and the Left/Right arrows.

### Fixed

- Correct Telex breve placement in `oa` and rimes following `qu` and `gi`.
- Reduce cross-application flicker and preserve Shift state.
- Protect Numpad input and non-text clipboard contents.
- Prioritize manual Vietnamese/English mode changes.
- Harden `Alt+Z` and `` Alt+` `` handling.
- Fall back to raw keystrokes for macro lookup.
- Preserve existing text at the 64-character buffer cap.
- Correct `uu` horn handling and `ươ -> uô` conversion.
- Unify mark toggle-off behavior and synchronize Backspace.
- Prioritize spell-check exceptions and handle mid-word `-ch` rimes.
- Add an Edit/RichEdit `ES_PASSWORD` fast path and runtime epoch protection.

## [1.0.0] - 2026-12-18

### Added

- Initial Windows release with Telex and VNI input, spell checking, macros,
  per-application settings, portable configuration and a system tray application.
