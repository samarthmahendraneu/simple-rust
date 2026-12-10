#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

cp -R "$ROOT/tests/ecosystem/serde_demo" "$WORK_DIR/serde_demo"
cargo run -p simplerust-cli -- cargo-build "$WORK_DIR/serde_demo" --online
cargo run -p simplerust-cli -- eject "$WORK_DIR/serde_demo" -o "$WORK_DIR/serde_ejected"
cargo test --manifest-path "$WORK_DIR/serde_ejected/Cargo.toml"
