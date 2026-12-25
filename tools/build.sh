#!/usr/bin/env bash
# Builds the Worker into build/. Needs `brew install rustup`, the wasm32-unknown-unknown target and `cargo install worker-build`.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
worker-build --release
