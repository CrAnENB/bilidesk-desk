#!/usr/bin/env bash
# Build a universal static library for iOS device + simulator from the Rust workspace.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RS="$ROOT/../rust"
OUT="$ROOT/build/ios"
mkdir -p "$OUT/universal"

export PATH="$HOME/.cargo/bin:$PATH"
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-16.0}"
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios >/dev/null 2>&1 || true

for target in aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios; do
  echo "== cargo build $target =="
  (cd "$RS" && cargo build --release -p bilidesk-ffi --target "$target")
done

# Merge simulator slices, then device + simulator into one XCFramework.
mkdir -p "$OUT/sim"
lipo -create \
  "$RS/target/aarch64-apple-ios-sim/release/libbilidesk_ffi.a" \
  "$RS/target/x86_64-apple-ios/release/libbilidesk_ffi.a" \
  -output "$OUT/sim/libbilidesk_ffi.a"

rm -rf "$OUT/BilideskFFI.xcframework"
xcodebuild -create-xcframework \
  -library "$RS/target/aarch64-apple-ios/release/libbilidesk_ffi.a" \
  -headers "$RS/include" \
  -library "$OUT/sim/libbilidesk_ffi.a" \
  -headers "$RS/include" \
  -output "$OUT/BilideskFFI.xcframework"

# The XcodeGen project links the device slice directly from this dir.
cp "$RS/target/aarch64-apple-ios/release/libbilidesk_ffi.a" "$OUT/universal/libbilidesk_ffi.a"
echo "== done: $OUT/BilideskFFI.xcframework =="
