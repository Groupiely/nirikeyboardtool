# DONE.md — nirikeyboardtool

## What Was Accomplished
- Built **`nirikeyboardtool` v0.1.0** in Rust (`#![forbid(unsafe_code)]`) with GTK4 + Libadwaita + CSS theming (`assets/style.css`, user-overridable via `~/.config/nirikeyboardtool/style.css`).
- Implemented **rootless, failsafe config engine** (`src/core/`):
  - `discovery.rs`: Resolves `$XDG_CONFIG_HOME/niri/config.kdl` / `~/.config/niri/config.kdl` and backs up all files into `tool-backup/<timestamp>/` (excluded from KDL discovery).
  - `include_graph.rs`: Stages `niri-copy.kdl` in `/tmp/nirikeyboardtool-<pid>/`, recursively resolves `include`s, sorts root vs user-created subdirs, and detects device tags (`laptop`, `pc1`, `pc2`, etc.).
  - `organizer.rs`: Extracts `binds {}`, categorizes into 5 groups (Window, Workspace, Desktop/Monitor, Settings, User Define), enforces `repeat=false` and `allow-inhibiting=false` safety defaults, and emits `WIP-KB.kdl` + `COMMENT-RESULT.MD`.
  - `validator.rs`: Runs `niri validate -c` before writing to `~/.config/niri/`.
  - `ext_port.rs`: Exposes `ExternalToolPort` trait for future companion tools.
- Implemented **Niri & XKB environment probe** (`src/env/probe.rs`) via `niri msg -j` (`keyboard-layouts`, `layers`, `outputs`) with graceful fallback.
- Implemented **GTK4/Libadwaita GUI** (`src/ui/`) with minimal header (GitHub Repo + Report Bug), in-app `COMMENT-RESULT.MD` viewer, non-intrusive `Quit` toast warning, and the red linear-grid **Timewatch Capture** widget (`"Keybind defined"` + Redo).
- Added `PLANS.md`, `OBJECTIVES.md`, `CHANGELOG.md`, `Work-in-Progress.md`, `README.md`, and `packaging/PKGBUILD`.

## `mise` & Runtimes
- `mise` was **not** used. Built with system `cargo`/`rustc`, `gtk4` (`4.24.2`), and `libadwaita-1` (`1.10.0`). No extra runtime is required beyond system `gtk4`, `libadwaita`, and `niri`.

## Binaries / Scripts in `~/.local/bin/`
- `~/.local/bin/nirikeyboardtool` -> `/home/groupie/Projets/LLM/nirikeyboardtool/target/release/nirikeyboardtool`

## How to Run, Verify, or Uninstall
- **Launch GUI:**
  ```bash
  nirikeyboardtool
  ```
- **Headless organize + validate:**
  ```bash
  nirikeyboardtool --organize-only
  ```
- **Verify tests, lint & 100-case torture suite:**
  ```bash
  cargo clippy --offline --all-targets -- -D warnings && cargo test --offline && uv run scripts/kb_db_audit.py
  ```
- **Uninstall:**
  ```bash
  rm -f ~/.local/bin/nirikeyboardtool
  ```
