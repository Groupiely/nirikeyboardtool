#!/usr/bin/env bash
set -euo pipefail

echo "Note: .sh installer scripts are not a silver bullet — on Arch Linux,"
echo "      prefer packaging/PKGBUILD (makepkg -si) or 'just install' when possible."
echo

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "$SCRIPT_DIR")"
BIN_SRC="$ROOT_DIR/target/release/nirikeyboardtool"

if [[ ! -x "$BIN_SRC" ]]; then
    echo "Building nirikeyboardtool in release mode..."
    (cd "$ROOT_DIR" && cargo build --release)
fi

BIN_DIR="$HOME/.local/bin"
SHARE_DIR="$HOME/.local/share"

install -Dm755 "$BIN_SRC" "$BIN_DIR/nirikeyboardtool"
install -Dm644 "$ROOT_DIR/assets/layouts.json" "$SHARE_DIR/nirikeyboardtool/layouts.json"
install -Dm644 "$ROOT_DIR/packaging/nirikeyboardtool.desktop" "$SHARE_DIR/applications/nirikeyboardtool.desktop"
install -Dm644 "$ROOT_DIR/packaging/nirikeyboardtool.1" "$SHARE_DIR/man/man1/nirikeyboardtool.1"

echo "Installed nirikeyboardtool -> $BIN_DIR/nirikeyboardtool"
echo "Installed .desktop         -> $SHARE_DIR/applications/nirikeyboardtool.desktop"

# Check if ~/.local/bin is in PATH
if [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
    echo
    echo "Warning: $BIN_DIR is not in your current \$PATH."
    SHELL_NAME="$(basename "${SHELL:-sh}")"
    case "$SHELL_NAME" in
        fish)
            RC_FILE="$HOME/.config/fish/config.fish"
            EXPORT_LINE="fish_add_path $BIN_DIR"
            ;;
        bash)
            RC_FILE="$HOME/.bashrc"
            EXPORT_LINE="export PATH=\"\$HOME/.local/bin:\$PATH\""
            ;;
        zsh)
            RC_FILE="$HOME/.zshrc"
            EXPORT_LINE="export PATH=\"\$HOME/.local/bin:\$PATH\""
            ;;
        dash|sh|*)
            RC_FILE="$HOME/.profile"
            EXPORT_LINE="export PATH=\"\$HOME/.local/bin:\$PATH\""
            ;;
    esac

    read -r -p "Detected shell '$SHELL_NAME'. Add $BIN_DIR to $RC_FILE? [y/N] " ans
    if [[ "${ans,,}" == "y" || "${ans,,}" == "yes" ]]; then
        mkdir -p "$(dirname "$RC_FILE")"
        printf '\n# Added by nirikeyboardtool installer\n%s\n' "$EXPORT_LINE" >> "$RC_FILE"
        echo "Updated $RC_FILE (restart your shell to apply)."
    else
        echo "Skipped PATH edit. You can run: $BIN_DIR/nirikeyboardtool"
    fi
fi

echo
echo "Reminder: Your Niri configs are stored in ~/.config/niri/ (backups in ~/.config/niri/niri-backup/)."
echo "We strongly recommend backing up ~/.config/niri/ with chezmoi, Pika Backup, or Déjà Dup."
echo "To uninstall anytime: nirikeyboardtool --uninstall (or Help -> Uninstall in the GUI)."
