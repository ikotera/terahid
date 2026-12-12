#!/bin/bash
# S0 の試作 (2) のビルド。成果物は $OUT（既定: $TMPDIR/terahid-spikes/swift）に作る。
# Rust の静的ライブラリ → swiftc で結合。重いので build-queue run 経由で呼ぶ: build-queue run spikes/gui-swift/build.sh
set -euo pipefail
cd "$(dirname "$0")"
OUT=${OUT:-${TMPDIR:-/tmp}/terahid-spikes/swift}
mkdir -p "$OUT"
CARGO_TARGET_DIR="$OUT/rust" cargo build --release --manifest-path core/Cargo.toml
swiftc -O -import-objc-header app/core.h app/main.swift \
  -Xlinker "$OUT/rust/release/libspike_core.a" -framework AppKit -o "$OUT/spike-gui-swift"
ls -l "$OUT/spike-gui-swift"
