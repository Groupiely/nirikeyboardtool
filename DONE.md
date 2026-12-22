# DONE.md — Niri Keybind Tool

## What Was Accomplished
- Built, security-hardened & UX-polished **Niri Keybind Tool** (`nirikeyboardtool` v0.9.9) in Rust (`#![forbid(unsafe_code)]`) with GTK4 + Libadwaita + 8 flat tonal CSS themes (`assets/style.css`, user-overridable via `~/.config/nirikeyboardtool/style.css`).
- **Rootless, failsafe config engine** (`src/core/`):
  - `mod.rs`: `validate_config` (`niri validate -c`), `parse_kdl_compat` (KDL v2 + v1), `read_regular_capped` (non-symlink + fd check + `Read::take` byte cap), `create_private_run_dir` (`0o700` under `$XDG_RUNTIME_DIR/nirikeyboardtool-run/`), `write_private_file` (`O_CREAT|O_EXCL` `0o600`), and `ToolHook`.
  - `discovery.rs`: Resolves `$XDG_CONFIG_HOME/niri/config.kdl`, creates a single byte-verified baseline backup (`~/.config/nirikeyboardtool/niri-backup/baseline/`), and blocks recursive custom-backup nesting.
  - `include_graph.rs`: Stages `niri-copy.kdl` in a private `0o700` runtime directory with `Drop` cleanup, resolves recursive `include`s safely, and tags device configs (`laptop`, `desktop`, `pc1`, `pc2`, `workstation`).
  - `organizer.rs`: Extracts `binds {}`, preserves `allow-when-locked=true`, action properties, and quoted `spawn` args; deduplicates hotkeys (`// [DUPLICATE OVERRIDDEN]`); computes tagged `+`/`-` diffs (`// [nkt-change]`); and applies ordered, commented `nkb/nirikbconfig.kdl` + separate per-device `nkb/<device>.kdl` while reversibly commenting out old `binds {}` blocks (`// [nkt-moved-to-nkb]`) after staged `niri validate -c`.
  - `layouts.rs`: Runtime-upgradable `assets/layouts.json` (6 canonical keyboards + 5 mouse tiers), XKB legend overlay, and validated VIA/QMK JSON import.
- **Environment & i18n** (`src/env.rs`, `src/i18n.rs`): `niri msg -j` probe, `.desktop` app picker, opt-in `VID:PID` device cache, and 4-language i18n (`en`, `fr`, `ja`, `ru`) with allowlist-sanitized locale codes.
- **GTK4/Libadwaita GUI** (`src/ui/`): Flat borderless collapsible category cards, live keypress highlighting, clickable keyboard/mouse keycaps with quick **Rebind** popup, **Timewatch Capture** with `[Mod][Ctrl][Alt][Shift]` chips + mouse/wheel support, 5-item **Help** menu + modal **Settings** popup, 3-key guided layout probe, RGPD-safe 3-way `Report` menu, startup backup wizard, **Diff** preview + **Apply** button, and in-app uninstall.
- **Packaging & CI**: `packaging/PKGBUILD` (PGP-signed tags), `packaging/.SRCINFO`, `scripts/install.sh` (fail-closed GPG tag + SHA-256 verification), `justfile`, `.github/workflows/ci.yml`, and `scripts/kb_db_audit.py` (parameterized `--count` torture suite).

## `mise` & Runtimes
- `mise` was **not** used. Built with `rustup`/`cargo` (`~/.cargo/bin`), system `gtk4`, `libadwaita-1`, and `niri`. No extra runtime is required.

## Binaries / Scripts in `~/.local/bin/`
- `~/.local/bin/nirikeyboardtool` -> `/home/groupie/Projets/LLM/nirikeyboardtool/target/release/nirikeyboardtool`

## How to Run, Verify, or Uninstall
- **Launch GUI:** `nirikeyboardtool`
- **Headless organize + validate:** `nirikeyboardtool --organize-only`
- **Verify lint, tests & 1000-case torture suite:**
  ```bash
  bash -n scripts/install.sh && cargo clippy --offline --all-targets -- -D warnings && cargo test --offline && cargo build --offline --release && uv run scripts/kb_db_audit.py --count 1000
  ```
- **Uninstall:** `nirikeyboardtool --uninstall` (or `Help -> Uninstall Niri Keybind Tool...` in the GUI)
