#!/usr/bin/env bash
set -euo pipefail

OUT_DIR="${1:-dist}"
TARGET_LABEL="${2:-$(uname -m)-$(uname -s | tr '[:upper:]' '[:lower:]')}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="$(grep -m1 '^version = ' "$ROOT/Cargo.toml" | sed -E 's/version = "(.*)"/\1/')"

cargo build --release -p simplerust-cli --manifest-path "$ROOT/Cargo.toml"
mkdir -p "$OUT_DIR"

BIN_SRC="$ROOT/target/release/simplerust"
EXT=""
if [ ! -f "$BIN_SRC" ] && [ -f "${BIN_SRC}.exe" ]; then
    BIN_SRC="${BIN_SRC}.exe"
    EXT=".exe"
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
PKG_NAME="simplerust-v${VERSION}-${TARGET_LABEL}"
mkdir -p "$STAGE_DIR/$PKG_NAME/tooling"
cp "$BIN_SRC" "$STAGE_DIR/$PKG_NAME/simplerust${EXT}"
cp -R "$ROOT/tooling/vscode-simplerust" "$ROOT/tooling/jetbrains-simplerust" "$ROOT/tooling/debug" "$STAGE_DIR/$PKG_NAME/tooling/"
cp "$ROOT/README.md" "$ROOT/CHANGELOG.md" "$STAGE_DIR/$PKG_NAME/"

ARCHIVE="$OUT_DIR/${PKG_NAME}.tar.gz"
tar -C "$STAGE_DIR" -czf "$ARCHIVE" "$PKG_NAME"

if command -v shasum >/dev/null 2>&1; then
    (cd "$OUT_DIR" && shasum -a 256 "${PKG_NAME}.tar.gz" > "${PKG_NAME}.sha256")
elif command -v sha256sum >/dev/null 2>&1; then
    (cd "$OUT_DIR" && sha256sum "${PKG_NAME}.tar.gz" > "${PKG_NAME}.sha256")
fi

echo "Packaged: $ARCHIVE"
