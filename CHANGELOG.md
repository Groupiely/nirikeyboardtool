# Changelog

All notable changes to `nirikeyboardtool` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.9.9] - 2026-12-22

### Security
- Replaced world-writable `/tmp` staging & preview files with private `0o700`/`0o600` directories under `$XDG_RUNTIME_DIR/nirikeyboardtool-run/` (`O_CREAT|O_EXCL` + guaranteed `Drop` cleanup).
- Added strict allowlist sanitization for `LANG`/`LC_ALL` (`sanitize_lang_code`) closing locale path traversal.
- Added bounded non-symlink file reads (`read_regular_capped` with fd check + `Read::take`) across KDL, JSON, CSS, locale, and `.desktop` loaders.
- Blocked recursive custom-backup nesting inside `~/.config/niri` (`create_backup_to`).
- Validated VIA/QMK/native JSON layouts before copying and sanitized imported filenames (`import_layout_json`).
- Hardened `--uninstall` to fail cleanly if `$HOME` is unset and made `scripts/install.sh` GPG tag verification fail-closed by default.

### Fixed
- Preserved `allow-when-locked=true`, action properties (e.g. `quit skip-confirmation=true`), and quoted numeric `spawn` arguments (e.g. `spawn "notify-send" "123"`) during KDL round-trip.
- Prevented `device-cache.json` from overwriting manual layout selections on relaunch, and cached `LayoutRegistry` in memory.

### Changed
- Structurally slimmed `src/` to 2,575 production lines (+96 lines of embedded security unit tests) by merging single-function modules and extracting shared GTK4 helpers with 1:1 feature parity.
- Renamed window title, welcome heading, and uninstall UI strings to **Niri Keybind Tool**.
- Upgraded **TimewatchCapture** with clickable `[Mod] [Ctrl] [Alt] [Shift]` toggle chips, mouse button & scroll-wheel capture, bare-`Esc` cancel, and bare-typing-key warnings.
- Redesigned `assets/style.css` to a flat, borderless tonal glass aesthetic (same plane when collapsed, subtle tonal wash when expanded) with tighter shortcut spacing.
- Added collapsible category cards with persistent open/closed state, live keypress highlighting, clickable keyboard/mouse keycaps with quick **Rebind** popups, and a slim 5-item **Help** menu + modal **Settings** popup.
- Fixed inline rebinding sync (`idle_add_local_once`) and duplicate-hotkey `niri validate` failures (`// [DUPLICATE OVERRIDDEN]`).
- Added single baseline backup (`~/.config/nirikeyboardtool/niri-backup/baseline/`), tagged `+`/`-` diff preview (`changes.diff` with `// [nkt-change]`), and **`Apply to Niri Config`** writing ordered, commented `nkb/nirikbconfig.kdl` + separate per-device `nkb/<device>.kdl` while reversibly commenting out old `binds {}` blocks (`// [nkt-moved-to-nkb]`).

## [0.9.0] - 2026-12-22

### Added
- Rootless `scripts/install.sh` with GitHub `HEAD` + SHA-256 binary fingerprint verification, shell `$PATH` check (`fish`/`bash`/`zsh`/`dash`), and backup reminders (`chezmoi` / `Pika Backup` / `Déjà Dup`).
- `nirikeyboardtool --uninstall` CLI & `Help -> Uninstall nirikeyboardtool...` GUI flow with optional `niri-backup/` restore.
- GitHub Actions `arch-package` job (`.pkg.tar.zst`) + standalone binary artifact upload + `packaging/.SRCINFO`.
- 2026 i18n JSON locale system (`en`, `fr`, `ja`, `ru`) + `TRANSLATING.md`.
- Canonical Keyboard & Mouse layout system (`assets/layouts.json`, runtime-upgradable without rebuild) + 3-key guided probe + opt-in `VID:PID` cache.
- RGPD-safe 3-way `Report` menu + `.github/ISSUE_TEMPLATE/*.yml`.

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
