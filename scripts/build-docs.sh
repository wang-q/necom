#!/usr/bin/env bash
set -e

# Get the directory of the script
SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )"
# Assuming the script is in scripts/, go up one level to project root
PROJECT_ROOT="$SCRIPT_DIR/.."

SRC_README="$PROJECT_ROOT/README.md"
DEST_README="$PROJECT_ROOT/docs/README.md"

echo "Syncing $SRC_README to $DEST_README..."

# Read content, replace 'docs/' with empty string for links, and write to destination.
# The help-text link points at the crate directory on GitHub, but inside the book the
# mirrored copy lives at docs/help/, so rewrite it as well.
sed -e 's|(docs/|(|g' -e 's|(crates/necom-cli/help/|(help/|g' "$SRC_README" > "$DEST_README"

echo "Sync complete."

# The CLI embeds its help text from `crates/necom-cli/help/` with `include_str!`,
# so that directory is the single source. mdBook can only read files under
# `docs/`, so mirror it here for the book build only. `docs/help/` is
# git-ignored and must never be edited by hand.
HELP_SRC="$PROJECT_ROOT/crates/necom-cli/help"
HELP_DEST="$PROJECT_ROOT/docs/help"

if [ -d "$HELP_SRC" ]; then
    echo "Mirroring $HELP_SRC to $HELP_DEST..."
    rm -rf "$HELP_DEST"
    cp -r "$HELP_SRC" "$HELP_DEST"
else
    echo "Error: $HELP_SRC not found." >&2
    exit 1
fi

echo "Building mdBook..."

# Run mdbook build from project root
cd "$PROJECT_ROOT"

if command -v mdbook &> /dev/null; then
    echo "Building mdBook..."
    mdbook build
    echo "Build successful! Output is in 'book/' directory."
else
    echo "mdbook not found in PATH. Skipping documentation build."
fi
