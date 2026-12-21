# Work in Progress (`nirikeyboardtool` v0.1)

Human-friendly status board of what is done and what remains.

## Done
- [x] Synced Niri wiki into `NiriDocumentations/` (`scripts/sync-niri-docs.sh`).
- [x] Finalized architecture: Rust (`#![forbid(unsafe_code)]`) + GTK4/Libadwaita + CSS theming.
- [x] Created `PLANS.md`, `OBJECTIVES.md`, `CHANGELOG.md`, `README.md`, `packaging/PKGBUILD`.
- [x] Core config engine (`discovery`, `include_graph`, `organizer`, `validator`, `ext_port`).
- [x] Niri/XKB environment probe (`niri msg -j` + fallback).
- [x] GTK4/Libadwaita UI + red linear-grid Timewatch capture widget.
- [x] `cargo clippy --all-targets -- -D warnings`, `cargo test` (2/2 passing), `cargo build --release`.
- [x] Linked `~/.local/bin/nirikeyboardtool` and updated `DONE.md`.

## Future (v0.2+)
- [ ] Add `Design/` visual assets when ready and refine CSS presets.
- [ ] Optional `Keybind<Device>.kdl` split-file writer UI toggle for multi-machine setups.
- [ ] Expand `src/core/` into full Niri helper (`window-rule`, `output`, `input`).
