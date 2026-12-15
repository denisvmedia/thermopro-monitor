#!/usr/bin/env bash
# Run from the repository root. Android's NDK supplies both C toolchains.
set -euo pipefail

ndk=$1
output=$2
export CARGO_TARGET_DIR=$3
api=26
case "$(uname -s)" in
  Darwin) host=darwin-x86_64 ;;
  Linux) host=linux-x86_64 ;;
  *) printf 'Use an Android NDK on macOS or x86_64 Linux.\n' >&2; exit 1 ;;
esac
bin="$ndk/toolchains/llvm/prebuilt/$host/bin"

build_target() (
  local abi="$1" target="$2" compiler="$3" variable="$4"
  export "CC_$variable=$bin/$compiler$api-clang"
  export "CXX_$variable=$bin/$compiler$api-clang++"
  export "AR_$variable=$bin/llvm-ar"
  local linker
  linker=$(printf '%s' "$variable" | tr '[:lower:]' '[:upper:]')
  export "CARGO_TARGET_${linker}_LINKER=$bin/$compiler$api-clang"
  export "CARGO_TARGET_${linker}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  export ANDROID_NDK_HOME="$ndk"
  export CMAKE_TOOLCHAIN_FILE="$ndk/build/cmake/android.toolchain.cmake"
  export ANDROID_ABI="$abi" ANDROID_PLATFORM="android-$api"
  cargo rustc --locked -p thermopro-ffi --lib --release --target "$target" --crate-type cdylib
  mkdir -p "$output/jniLibs/$abi"
  "$bin/llvm-strip" --strip-debug \
    "$CARGO_TARGET_DIR/$target/release/libthermopro_ffi.so" \
    -o "$output/jniLibs/$abi/libthermopro_ffi.so"
)

build_target arm64-v8a aarch64-linux-android aarch64-linux-android aarch64_linux_android
build_target x86_64 x86_64-linux-android x86_64-linux-android x86_64_linux_android
mkdir -p "$output/kotlin" "$output/assets"
cp android/LICENSE "$output/assets/heatplan-license.txt"
cargo run --locked -p thermopro-ffi --features bindgen --bin uniffi-bindgen -- \
  generate --library "$output/jniLibs/arm64-v8a/libthermopro_ffi.so" \
  --language kotlin --out-dir "$output/kotlin" --no-format
python3 macos/scripts/licenses.py "$output/assets/licenses.json" aarch64-linux-android x86_64-linux-android
