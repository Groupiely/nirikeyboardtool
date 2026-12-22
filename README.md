# nirikeyboardtool

A minimal, rootless, failsafe keybind organizer and editor for the [Niri](https://github.com/niri-wm/niri) Wayland compositor.

## Goal
- **Read & organize** your Niri `binds {}` (across `config.kdl` and `include`s) into clean categories (`WIP-KB.kdl` + `KEYBIND-GUIDE.md`).
- **Never break your config**: backs up `~/.config/niri/` to `niri-backup/` with byte-for-byte diff verification, stages in `/tmp`, and runs `niri validate -c` before writing.
- **Visual & fast**: native GTK4/Libadwaita UI with zero background daemon, CSS theming, and runtime-updatable keyboard/mouse layouts.

![Failsafe Workflow](docs/flow.svg)

---

## Use (Quick Guide)

1. **Launch & Backup**: Run `nirikeyboardtool`. Confirm the startup prompt to create a diff-verified backup in `~/.config/niri/niri-backup/` (or choose a custom folder).
2. **Inspect & Edit**:
   - Hover any keybind row to light up its keys/mouse buttons on the map (or hover any key on the map to highlight matching binds).
   - Click a keybind badge to re-capture it with the red linear-grid **Timewatch** widget.
   - Toggle **Unused Actions** (top-left) to browse unbound Niri actions (`[TO BE SET]` in red, `[SHOULD BE SET]` in yellow).
3. **Add & Validate**: Use **+ Add Keybind** (or **Choose App...** for `.desktop` apps), then click **Backup & Validate** to write `WIP-KB.kdl` and `KEYBIND-GUIDE.md`.
   - Headless CLI mode: `nirikeyboardtool --organize-only`

![UI Layout Overview](docs/ui-preview.svg)

---

## Build & Install

### Dependencies
- `gtk4`, `libadwaita`, `niri`, `cargo` (optional: `just`, `bat`, `fd`, `wev`)

### Quick Installer (`.sh`)
> **Note:** `.sh` installer scripts are not a silver bullet — on Arch Linux, prefer [packaging/PKGBUILD](packaging/PKGBUILD) (`makepkg -si`) or `just install` when possible.

```bash
./scripts/install.sh
```
Installs to `~/.local/bin/nirikeyboardtool` + `~/.local/share/applications/nirikeyboardtool.desktop`, checks `$PATH` (bash/zsh/fish/dash), and reminds you to back up `~/.config/niri/` (with **chezmoi**, **Pika Backup**, or **Déjà Dup**).

To uninstall cleanly (with option to restore your pre-tool `niri-backup/`):
```bash
nirikeyboardtool --uninstall
```
*(Or via **Help → Uninstall nirikeyboardtool...** in the GUI.)*

### Compile & Install (`/usr/local/bin` + manpage + `.desktop`)
```bash
cargo build --release
just install
```
*(Or run directly from `target/release/nirikeyboardtool`.)*

---

## Data Privacy Value
- **We take no information from any user.**
- Zero telemetry, zero cookies, zero keybind/command logging.
- The **only** data ever sent (strictly **opt-in**) is hardware shape/model metadata (`VID:PID`, keyboard/mouse layout ID) that you explicitly choose to share to update our Mouse & Keyboard database — which updates at runtime (`~/.config/nirikeyboardtool/layouts.json` or `/usr/local/share/nirikeyboardtool/layouts.json`) **without needing a rebuild**.
- **If you ever see unexpected network activity, please report it immediately** via the in-app **Report** menu or GitHub Issues.
