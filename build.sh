#!/bin/sh
# Builds the pass page's WebAssembly into web/pkg, then the portal that embeds it.
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli 0.2.130 (the version in
# pass/Cargo.toml). Extra arguments go to the portal build:
#   ./build.sh --target armv7-unknown-linux-musleabihf
set -e
cd "$(dirname "$0")"
cargo build --release -p pass --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir web/pkg target/wasm32-unknown-unknown/release/pass.wasm
if [ "$1" = "--target" ]; then
  cargo zigbuild --release -p portal "$@"
else
  cargo build --release -p portal "$@"
fi
