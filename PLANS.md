# PLANS.md — Agent Orchestration & Architecture Guide (`nirikeyboardtool`)

> [!IMPORTANT]
> **Global Rules & Skills Reminder for All Agents**
> Before executing any task in this repository:
> 1. **Enforce Global Rules**:
>    - Never install system packages via `pacman`, `apt`, `pip`, or `pip install --user`.
>    - Never run bare `python`, `python3`, `pip`, or `pip3` — always use `uv` / `uvx` for any Python helper scripts.
>    - Use `mise` strictly project-locally (`mise use -l ...`) if a runtime is needed, never globally (`mise use -g` is forbidden).
>    - Always update `DONE.md` upon completing project work, and update `~/Documents/Wiki/Projects/nirikeyboardtool/` with an ELI5 note.
>    - Use Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`).
> 2. **Use Available Default Subagents & Skills**:
>    - Delegate broad codebase/docs surveys to the **`research`** subagent (read-only) to keep your context clean.
>    - Use **`self`** for isolated parallel implementation slices when appropriate.
>    - Check global skills (`uv-workflow-manager`, `run-workflow`, `agy-customizations`, etc.) whenever a task touches those domains.

---

## 1. Architectural Invariants (Do Not Break)

1. **`#![forbid(unsafe_code)]`**: Every Rust crate/module in `src/` must compile with zero `unsafe` blocks.
2. **Core / UI Separation**:
   - `src/core/` and `src/env/` must have **zero** GTK4/Libadwaita imports. They must be usable from a CLI, tests, or future full-Niri-helper modules (`window-rule`, `output`, `input`).
   - `src/ui/` only consumes `core` and `env` via clean structs/traits.
3. **Failsafe-First Config Mutation**:
   - **Backup first**: Before touching or writing any config, copy `~/.config/niri/` into `~/.config/niri/tool-backup/<timestamp>/`.
   - **Never scan `tool-backup/`**: Discovery and `include` resolution must explicitly ignore `tool-backup`.
   - **Stage in `/tmp`**: Copy `config.kdl` to `/tmp/nirikeyboardtool-<uid>/niri-copy.kdl` (and mirror includes) before running `niri validate -c`.
   - **Atomic promotion**: Only write to `~/.config/niri/` if `niri validate -c <staged>` exits with `0`. If validation fails, abort and leave the user's config untouched.
4. **Privacy & Zero-Logging Guarantee**:
   - Never log, print, or transmit keybind hotkeys, `spawn`/`spawn-sh` commands, URLs, or file paths externally.
   - Any opt-in community DB submission (`submit_community_mapping`) is strictly limited to `{ vid_pid, model_name, kb_layout_id, mouse_layout_id }`.
   - Temporary guide previews in `/tmp` must be removed on popup close.
5. **Minimal UI Philosophy**:
   - No pre-populated outbind/inbind clutter by default.
   - Header bar keeps only **GitHub Repo** and **Report Bug** external links alongside core controls.
   - All visual tokens (colors, spacing, radii, timewatch grid animation) live in `assets/style.css` and are overridable via `~/.config/nirikeyboardtool/style.css`.

---

## 2. Module Map & Ownership

| Module | Responsibility | Key Types / Entrypoints |
| :--- | :--- | :--- |
| `src/core/discovery.rs` | XDG/HOME config lookup & `tool-backup` creation | `NiriPaths`, `create_backup()` |
| `src/core/include_graph.rs` | `niri-copy.kdl` staging, recursive `include` graph, device file detection (`laptop`/`pc1`/`pc2`) | `IncludeGraph`, `discover_includes()` |
| `src/core/organizer.rs` | Extract `binds {}`, categorize into 5 groups, inject `repeat=false` & `allow-inhibiting=false`, emit `WIP-KB.kdl` + `COMMENT-RESULT.MD` | `KeybindEntry`, `BindCategory`, `reorganize_binds()` |
| `src/core/validator.rs` | Run `niri validate -c` on staged config | `validate_config()` |
| `src/core/ext_port.rs` | Open extension trait/hook for future external tools | `ExternalToolPort`, `ToolEvent` |
| `src/env/probe.rs` | Query `niri msg -j` (`keyboard-layouts`, `layers`, `outputs`) + XKB fallback | `EnvironmentSnapshot`, `probe_environment()` |
| `src/ui/window.rs` | Main Libadwaita window, 5-category list, `COMMENT-RESULT.MD` viewer, `Quit` toast warning, CSS loader | `MainWindow` |
| `src/ui/timewatch_capture.rs` | Red linear-grid timewatch keybind capture widget + `"Keybind defined"` + Redo | `TimewatchCapture` |

---

## 3. Agent Execution Checklist

1. **Before coding**: Read `NiriDocumentations/Configuration:-Key-Bindings.md` and `NiriDocumentations/Configuration:-Include.md` for exact KDL syntax.
2. **After every module**: Run `cargo test` and `cargo clippy --all-targets -- -D warnings`.
3. **Config verification**: Test generated KDL against `niri validate -c <temp_path>`.
4. **Update tracking & PKGBUILD**: Keep `Work-in-Progress.md`, `CHANGELOG.md`, and `packaging/PKGBUILD` (Arch Rust guidelines: no `.install` needed since `pacman` alpm hooks handle `.desktop`/manpages; verify with `makepkg --printsrcinfo`, `updpkgsums`, and `namcap` when building packages) accurate after each milestone.
