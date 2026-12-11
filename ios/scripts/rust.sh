#!/bin/sh
# Builds the Rust core (ffi/) as a static library for what Xcode builds, a
# device or the simulator, and generates its Swift bindings into
# ios/Generated. Xcode runs it before every build; run it by hand once
# before xcodegen. It always builds Rust in release mode.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$here/.." && pwd)
out="$here/Generated"
platform=${PLATFORM_NAME:-iphoneos}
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

case "$platform" in
  iphoneos) target=aarch64-apple-ios ;;
  iphonesimulator) target=aarch64-apple-ios-sim ;;
  *) echo "rust.sh: unknown platform $platform" >&2; exit 1 ;;
esac
cargo build --manifest-path "$root/Cargo.toml" -p thermopro-ffi --release --target "$target"

# Each platform keeps its own library: the build finds it by the name.
lib="$CARGO_TARGET_DIR/$target/release/libthermopro_ffi.a"
mkdir -p "$out/$platform"
cmp -s "$lib" "$out/$platform/libthermopro_ffi.a" 2>/dev/null || cp "$lib" "$out/$platform/libthermopro_ffi.a"

new=$(mktemp -d)
trap 'rm -rf "$new"' EXIT
cargo run --manifest-path "$root/Cargo.toml" -q -p thermopro-ffi --features bindgen --bin uniffi-bindgen -- \
  generate --library "$lib" --language swift --out-dir "$new"
# Swift finds a C module by the name module.modulemap in an include path.
mv "$new/thermopro_ffiFFI.modulemap" "$new/module.modulemap"
for f in "$new"/*; do
  cmp -s "$f" "$out/$(basename "$f")" 2>/dev/null || cp "$f" "$out/"
done
# The components and their licenses, for the About screen.
python3 "$root/macos/scripts/licenses.py" "$out/licenses.json" aarch64-apple-ios
