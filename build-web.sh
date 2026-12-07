#!/usr/bin/env bash
# Build the website into web/: compiles the translator to WebAssembly.
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version 0.2.100
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown -p andur-web
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
  target/wasm32-unknown-unknown/release/andur_web.wasm
echo "Built. Preview with: python3 -m http.server -d web 8000"
