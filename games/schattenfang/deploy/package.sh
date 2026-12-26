#!/bin/sh
# Builds for 32 and 64 bit Raspberry Pi and packs both with the installer:
# target/schattenfang-pi.tar.gz. Needs cargo-zigbuild and zig besides build.sh's tools.
set -e
cd "$(dirname "$0")/../../.."
games/schattenfang/build.sh --target armv7-unknown-linux-musleabihf
games/schattenfang/build.sh --target aarch64-unknown-linux-musl
OUT=target/schattenfang-pi
rm -rf "$OUT"
mkdir -p "$OUT"
cp target/armv7-unknown-linux-musleabihf/release/schattenfang "$OUT/schattenfang-armv7"
cp target/aarch64-unknown-linux-musl/release/schattenfang "$OUT/schattenfang-aarch64"
cp games/schattenfang/deploy/install.sh "$OUT/"
tar -C target --owner=0 --group=0 -czf "$OUT.tar.gz" schattenfang-pi
echo "$OUT.tar.gz"
