# Changelog

All notable changes to `nirikeyboardtool` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-22

### Added
- Canonical Keyboard & Mouse Layout System (`assets/layouts.json`, `src/core/layouts.rs`) covering 60%/65% ANSI & ISO (AULA F68)/75%/TKL/Full keyboards and 3/5/6/8/9+ button mouse tiers, plus XKB legend overlay (`QWERTY`/`AZERTY`/`QWERTZ`).
- BrakeTools-inspired 3-key guided layout probe (`src/ui/layout_probe.rs`) for generic HID controllers.
- `PLANS.md`, `OBJECTIVES.md`, `CHANGELOG.md`, `Work-in-Progress.md`, `README.md`, and `packaging/PKGBUILD`.
- Rust + GTK4/Libadwaita project with `#![forbid(unsafe_code)]` and CSS theming (`assets/style.css` + `~/.config/nirikeyboardtool/style.css` override).
- Core engine (`src/core/`): rootless `tool-backup/` creation, `/tmp` `niri-copy.kdl` staging, recursive `include` resolution, 5-category `WIP-KB.kdl` + `COMMENT-RESULT.MD` generation, `repeat=false` / `allow-inhibiting=false` safety defaults, `niri validate -c` failsafe gate, and `ExternalToolPort`.
- Environment probe (`src/env/probe.rs`) using `niri msg -j` (`keyboard-layouts`, `layers`, `outputs`).
- GTK4 GUI (`src/ui/`): minimal header (GitHub Repo & Report Bug), red linear-grid Timewatch keybind capture widget (`"Keybind defined"` + Redo), `Quit` toast warning, and `COMMENT-RESULT.MD` viewer.
- Integration tests (`tests/core_tests.rs`) verified against `niri validate`.
