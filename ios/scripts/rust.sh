#!/bin/sh
# Packages the Rust core (ffi/) and its Swift bindings for iOS devices and
# simulators. Run it once before XcodeGen. Xcode then runs it before
# building the app and widgets.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$here/.." && pwd)
out="$here/Generated"
# Xcode starts scripts with a short PATH: add the usual places of cargo.
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin"
# The targets for iOS come with rustup. A cargo from Homebrew has none, so
# rustup's own goes first.
rustup=$(command -v rustup || true)
[ -n "$rustup" ] || { echo "rust.sh: rustup is required for the iOS targets" >&2; exit 1; }
# Xcode also puts its bare clang first, which knows no SDK by itself; the
# one in /usr/bin finds the SDK of this Mac for the build tools.
PATH="$(dirname "$("$rustup" which cargo)"):/usr/bin:$PATH"
export CARGO_TARGET_DIR="$here/build/rust"
# Xcode points these at the iOS SDK. The build tools that run on this Mac
# must not use it; rustc and cc find the SDK of the target themselves.
unset SDKROOT MACOSX_DEPLOYMENT_TARGET
export IPHONEOS_DEPLOYMENT_TARGET=17.0

device=aarch64-apple-ios
simulator=aarch64-apple-ios-sim
for target in "$device" "$simulator"; do
  cargo build --locked --manifest-path "$root/Cargo.toml" -p thermopro-ffi --release --target "$target"
done

device_lib="$CARGO_TARGET_DIR/$device/release/libthermopro_ffi.a"
simulator_lib="$CARGO_TARGET_DIR/$simulator/release/libthermopro_ffi.a"
mkdir -p "$out"
new=$(mktemp -d "$out/.rust.XXXXXX")
trap 'rm -rf "$new"' EXIT
cargo run --locked --manifest-path "$root/Cargo.toml" -q -p thermopro-ffi --features bindgen --bin uniffi-bindgen -- \
  generate --library "$device_lib" --language swift --out-dir "$new"

headers="$new/headers"
mkdir "$headers"
mv "$new/thermopro_ffiFFI.h" "$headers/"
mv "$new/thermopro_ffiFFI.modulemap" "$headers/module.modulemap"

bundle="$out/ThermoProFFI.xcframework"
# Keep the existing bundle when its slices and headers already match.
if ! cmp -s "$device_lib" "$bundle/ios-arm64/libthermopro_ffi.a" ||
   ! cmp -s "$simulator_lib" "$bundle/ios-arm64-simulator/libthermopro_ffi.a" ||
   ! diff -qr "$headers" "$bundle/ios-arm64/Headers" >/dev/null 2>&1 ||
   ! diff -qr "$headers" "$bundle/ios-arm64-simulator/Headers" >/dev/null 2>&1 ||
   [ ! -f "$bundle/Info.plist" ]; then
  xcodebuild -create-xcframework \
    -library "$device_lib" -headers "$headers" \
    -library "$simulator_lib" -headers "$headers" \
    -output "$new/ThermoProFFI.xcframework"
  rm -rf "$bundle"
  mv "$new/ThermoProFFI.xcframework" "$bundle"
fi
cmp -s "$new/thermopro_ffi.swift" "$out/thermopro_ffi.swift" || mv "$new/thermopro_ffi.swift" "$out/"
# The components and their licenses, for the About screen.
python3 "$root/macos/scripts/licenses.py" "$out/licenses.json" "$device"
