#!/bin/sh
# Builds the browser's WebAssembly into web/pkg, then the server that embeds the page.
# Needs the same tools as the portal's build.sh, and takes the same arguments:
#   games/schattenfang/build.sh --target armv7-unknown-linux-musleabihf
set -e
cd "$(dirname "$0")/../.."
cargo build --release -p schattenfang-client --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-name client --out-dir games/schattenfang/web/pkg \
  target/wasm32-unknown-unknown/release/schattenfang_client.wasm
if [ "$1" = "--target" ]; then
  cargo zigbuild --release -p schattenfang "$@"
else
  cargo build --release -p schattenfang "$@"
fi
