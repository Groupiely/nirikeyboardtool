# DONE.md — nirikeyboardtool

## What Was Accomplished
- Built & security-hardened **`nirikeyboardtool` v0.9.9** in Rust (`#![forbid(unsafe_code)]`) with GTK4 + Libadwaita + 8 CSS themes (`assets/style.css`, user-overridable via `~/.config/nirikeyboardtool/style.css`).
- **Rootless, failsafe config engine** (`src/core/`):
  - `mod.rs`: `validate_config` (`niri validate -c`), `parse_kdl_compat` (KDL v2 + v1), `read_regular_capped` (non-symlink + fd check + `Read::take` byte cap), `create_private_run_dir` (`0o700` under `$XDG_RUNTIME_DIR/nirikeyboardtool-run/`), `write_private_file` (`O_CREAT|O_EXCL` `0o600`), and `ToolHook`.
  - `discovery.rs`: Resolves `$XDG_CONFIG_HOME/niri/config.kdl`, backs up to `niri-backup/<timestamp>/` with byte-for-byte verification, and blocks recursive custom-backup nesting.
  - `include_graph.rs`: Stages `niri-copy.kdl` in a private `0o700` runtime directory with `Drop` cleanup, resolves recursive `include`s safely, and tags device configs (`laptop`, `desktop`, `pc1`, `pc2`, `workstation`).
  - `organizer.rs`: Extracts `binds {}`, preserves `allow-when-locked=true`, action properties (`skip-confirmation=true`, etc.), and quoted `spawn` args; enforces `repeat=false` and `allow-inhibiting=false` safety defaults; emits `WIP-KB.kdl` + `KEYBIND-GUIDE.md`.
  - `layouts.rs`: Runtime-upgradable `assets/layouts.json` (6 canonical keyboards + 5 mouse tiers), XKB legend overlay, and validated VIA/QMK JSON import.
- **Environment & i18n** (`src/env.rs`, `src/i18n.rs`): `niri msg -j` probe, `.desktop` app picker, opt-in `VID:PID` device cache, and 4-language i18n (`en`, `fr`, `ja`, `ru`) with allowlist-sanitized locale codes.
- **GTK4/Libadwaita GUI** (`src/ui/`): Cached `LayoutRegistry`, bidirectional keyboard/mouse/list hover, red linear-grid Timewatch capture, 3-key guided layout probe, RGPD-safe 3-way `Report` menu, startup backup wizard, and in-app uninstall.
- **Packaging & CI**: `packaging/PKGBUILD` (PGP-signed tags), `packaging/.SRCINFO`, `scripts/install.sh` (fail-closed GPG tag + SHA-256 verification), `justfile`, `.github/workflows/ci.yml`, and `scripts/kb_db_audit.py` (100-case torture suite).

## `mise` & Runtimes
- `mise` was **not** used. Built with `rustup`/`cargo` (`~/.cargo/bin`), system `gtk4`, `libadwaita-1`, and `niri`. No extra runtime is required.

## Binaries / Scripts in `~/.local/bin/`
- `~/.local/bin/nirikeyboardtool` -> `/home/groupie/Projets/LLM/nirikeyboardtool/target/release/nirikeyboardtool`

## How to Run, Verify, or Uninstall
- **Launch GUI:** `nirikeyboardtool`
- **Headless organize + validate:** `nirikeyboardtool --organize-only`
- **Verify lint, tests & 100-case torture suite:**
  ```bash
  cargo clippy --offline --all-targets -- -D warnings && cargo test --offline && cargo build --offline --release && uv run scripts/kb_db_audit.py
  ```
- **Uninstall:** `nirikeyboardtool --uninstall` (or `Help -> Uninstall nirikeyboardtool...` in the GUI)
