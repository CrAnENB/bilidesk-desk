#!/usr/bin/env bash
# Build Rust FFI + JNI shared libraries into the Android project, from CI or locally.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RS="$ROOT/rust"
AND="$ROOT/android"
JNI_DIR="$AND/app/src/main/jniLibs"
NDK="${ANDROID_NDK_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}/ndk/27.1.12297006}"

command -v rustup >/dev/null && rustup target add aarch64-linux-android x86_64-linux-android >/dev/null 2>&1 || true
mkdir -p "$JNI_DIR/arm64-v8a" "$JNI_DIR/x86_64"

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android27-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android27-clang"

for target in aarch64-linux-android x86_64-linux-android; do
  echo "== cargo build $target =="
  (cd "$RS" && cargo build --release -p bilidesk-ffi --target "$target")
done

cp "$RS/target/aarch64-linux-android/release/libbilidesk_ffi.so" "$JNI_DIR/arm64-v8a/"
cp "$RS/target/x86_64-linux-android/release/libbilidesk_ffi.so" "$JNI_DIR/x86_64/"

CC="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
SYSROOT="$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include"
"$CC/aarch64-linux-android27-clang" -std=c11 -fPIC -shared -I"$RS/include" -I"$SYSROOT" \
  -L"$JNI_DIR/arm64-v8a" -lbilidesk_ffi \
  -o "$JNI_DIR/arm64-v8a/libbilidesk_jni.so" "$AND/jni/bilidesk_jni.c"
"$CC/x86_64-linux-android27-clang" -std=c11 -fPIC -shared -I"$RS/include" -I"$SYSROOT" \
  -L"$JNI_DIR/x86_64" -lbilidesk_ffi \
  -o "$JNI_DIR/x86_64/libbilidesk_jni.so" "$AND/jni/bilidesk_jni.c"

echo "== native libs ready =="
