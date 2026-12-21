# OBJECTIVES.md — v0.1 Goals & Acceptance Criteria

## Primary Objective
Deliver **`nirikeyboardtool` v0.1**, a lightweight, rootless, failsafe Niri keybind organizer and editor in Rust + GTK4/Libadwaita.

## Measurable Milestones

### 1. Rootless Discovery & Backup (`src/core/discovery.rs`)
- [ ] Resolves `$XDG_CONFIG_HOME/niri/config.kdl` or falls back to `$HOME/.config/niri/config.kdl`.
- [ ] Copies all existing Niri config files to `~/.config/niri/tool-backup/<timestamp>/` before any edits.
- [ ] Never includes or parses `tool-backup/` during KDL discovery.

### 2. Include Graph & Staging (`src/core/include_graph.rs`)
- [ ] Stages `config.kdl` as `niri-copy.kdl` in `/tmp/nirikeyboardtool-<uid>/`.
- [ ] Resolves recursive `include` directives (relative, absolute, `~/`, `optional=true`), ordered by directory then alphabetically, separating user-created directories.
- [ ] Detects device-specific keybind configs (e.g., `laptop`, `pc1`, `pc2`) and maps them to `Keybind<Device>.kdl` in `niri-copy.kdl`.

### 3. Categorization, Safety Defaults & Comments (`src/core/organizer.rs`)
- [ ] Generates `WIP-KB.kdl` (and `keybinds.kdl` on apply) with valid Niri `binds { ... }` syntax.
- [ ] Sorts binds into 5 clear categories:
  1. Window Management / Movement
  2. Workspace Movement
  3. Desktop / Monitor / Output Movement
  4. Settings & System Controls
  5. User Define (`spawn` / `spawn-sh`)
- [ ] Applies `repeat=false` on scroll/window-cycling/toggle/quit/spawn binds where appropriate.
- [ ] Applies `allow-inhibiting=false` on VM-safe escape/system binds (`toggle-keyboard-shortcuts-inhibit`, lock, quit).
- [ ] Emits concise ELI5/ELI8 KDL comments and full explanations in `COMMENT-RESULT.MD`.

### 4. Failsafe Validation (`src/core/validator.rs`)
- [ ] Validates staged `niri-copy.kdl` via `niri validate -c` before touching live config.
- [ ] Aborts cleanly without modifying user files if validation fails.

### 5. Environment Probe & Minimal CSS-Themable GUI (`src/env/`, `src/ui/`)
- [ ] Queries `niri msg -j` (`keyboard-layouts`, `layers`, `outputs`) with graceful fallback.
- [ ] Displays only **GitHub Repo** and **Report Bug** external buttons; no default outbind/inbind clutter.
- [ ] Stylized **Timewatch Capture** widget: turns red with linear grid sweep during capture, then shows `"Keybind defined"` + Redo.
- [ ] Non-intrusive toast/popup warning when binding `quit` / Close Niri.
- [ ] In-app `COMMENT-RESULT.MD` viewer + user CSS override (`~/.config/nirikeyboardtool/style.css`).
- [ ] Exposes `ExternalToolPort` trait in `src/core/ext_port.rs` for future companion tools.
