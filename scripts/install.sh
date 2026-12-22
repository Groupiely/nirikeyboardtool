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

# Tamper & integrity check: compare local HEAD / GPG tag against GitHub + SHA-256 of compiled binary
if command -v git >/dev/null 2>&1 && git -C "$ROOT_DIR" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    LOCAL_HEAD="$(git -C "$ROOT_DIR" rev-parse HEAD)"
    REMOTE_HEAD="$(git ls-remote https://github.com/Groupiely/nirikeyboardtool.git refs/heads/main 2>/dev/null | awk '{print $1}' || true)"
    if [[ -n "$REMOTE_HEAD" && "$LOCAL_HEAD" != "$REMOTE_HEAD" ]]; then
        echo "Warning: local HEAD ($LOCAL_HEAD) differs from GitHub main ($REMOTE_HEAD)."
        read -r -p "Continue installing anyway? [y/N] " cont
        [[ "${cont,,}" == "y" || "${cont,,}" == "yes" ]] || exit 1
    fi
    EXACT_TAG="$(git -C "$ROOT_DIR" describe --tags --exact-match HEAD 2>/dev/null || true)"
    if [[ -n "$EXACT_TAG" ]]; then
        if git -C "$ROOT_DIR" verify-tag "$EXACT_TAG" >/dev/null 2>&1; then
            echo "Verified GPG tag: $EXACT_TAG"
        else
            echo "ERROR: GPG verification failed for tag '$EXACT_TAG'." >&2
            echo "       Import release signing key 1513A3E3C26F6F3E55F14A4AE39121B5BD276318 and retry," >&2
            echo "       or set ALLOW_UNVERIFIED_TAG=1 if you audited this checkout yourself." >&2
            [[ "${ALLOW_UNVERIFIED_TAG:-0}" == "1" ]] || exit 1
        fi
    fi
fi

COMPILED_SHA256="$(sha256sum "$BIN_SRC" | awk '{print $1}')"
echo "Compiled binary SHA-256: $COMPILED_SHA256"

install -Dm755 "$BIN_SRC" "$BIN_DIR/nirikeyboardtool"
INSTALLED_SHA256="$(sha256sum "$BIN_DIR/nirikeyboardtool" | awk '{print $1}')"
if [[ "$COMPILED_SHA256" != "$INSTALLED_SHA256" ]]; then
    echo "ERROR: SHA-256 mismatch after install! Aborting." >&2
    rm -f "$BIN_DIR/nirikeyboardtool"
    exit 1
fi
echo "Verified installed SHA-256: $INSTALLED_SHA256 (exact match)"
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
