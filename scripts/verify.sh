#!/usr/bin/env bash
set -euo pipefail

echo "==> Checking formatting..."
cargo fmt --all -- --check

echo "==> Running clippy..."
cargo clippy --workspace --all-targets -- -D warnings

echo "==> Running workspace tests..."
cargo test --workspace

echo "==> All verification checks passed!"
