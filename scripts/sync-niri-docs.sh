#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"

DOCS_DIR="$REPO_ROOT/NiriDocumentations"
CACHE_DIR="$DOCS_DIR/.niri-sparse-cache"
TREE_HASH_FILE="$DOCS_DIR/.wiki-tree-hash"

REMOTE_URL="https://github.com/niri-wm/niri.git"
BRANCH="main"
SUBDIR="docs/wiki"

mkdir -p "$DOCS_DIR"

if [[ ! -d "$CACHE_DIR/.git" ]]; then
    echo "Initializing sparse clone of $REMOTE_URL ($SUBDIR)..."
    git clone --filter=blob:none --no-checkout --depth=1 --sparse --branch "$BRANCH" "$REMOTE_URL" "$CACHE_DIR"
    git -C "$CACHE_DIR" sparse-checkout set --no-cone "/$SUBDIR/"
else
    echo "Checking $REMOTE_URL for updates to $SUBDIR..."
    git -C "$CACHE_DIR" fetch --depth=1 origin "$BRANCH"
fi

NEW_HASH="$(git -C "$CACHE_DIR" rev-parse "origin/$BRANCH:$SUBDIR")"
OLD_HASH=""
if [[ -f "$TREE_HASH_FILE" ]]; then
    OLD_HASH="$(cat "$TREE_HASH_FILE")"
fi

if [[ "$NEW_HASH" == "$OLD_HASH" ]]; then
    echo "Niri documentation is already up to date (tree: $NEW_HASH)."
    exit 0
fi

echo "Updating Niri documentation (tree: ${OLD_HASH:-none} -> $NEW_HASH)..."
git -C "$CACHE_DIR" checkout -f "origin/$BRANCH"

# Replace only non-hidden entries in DOCS_DIR so cache and hash files stay intact
find "$DOCS_DIR" -mindepth 1 -maxdepth 1 ! -name '.niri-sparse-cache' ! -name '.wiki-tree-hash' -exec rm -rf {} +
cp -a "$CACHE_DIR/$SUBDIR/." "$DOCS_DIR/"

printf '%s\n' "$NEW_HASH" > "$TREE_HASH_FILE"
echo "Done. Synced $SUBDIR into $DOCS_DIR."
