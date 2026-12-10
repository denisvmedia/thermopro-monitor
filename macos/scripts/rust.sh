#!/bin/sh
# Builds the Rust core (ffi/) as a static library for the architectures
# Xcode builds, and generates its Swift bindings into macos/Generated.
# Xcode runs it before every build; run it by hand once before xcodegen.
# It always builds Rust in release mode: a debug build is slow and 250 MB.
#
# STANDALONE=YES (set by the AppStore configuration, or by hand) builds the
# core without its "server" feature: no server mode, no air conditioners
# and no HTTP client, for the Mac App Store.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$here/.." && pwd)
out="$here/Generated"
# Xcode starts scripts with a short PATH: add the usual places of cargo.
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin"
# A folder of its own keeps this build apart from the server's in target/,
# and the standalone build apart from the full one.
features=""
export CARGO_TARGET_DIR="$here/build/rust"
if [ "${STANDALONE:-NO}" = YES ]; then
  features="--no-default-features"
  CARGO_TARGET_DIR="$here/build/rust-standalone"
fi

libs=""
for arch in ${ARCHS:-$(uname -m)}; do
  case "$arch" in
    arm64) target=aarch64-apple-darwin ;;
    x86_64) target=x86_64-apple-darwin ;;
    *) echo "rust.sh: unknown architecture $arch" >&2; exit 1 ;;
  esac
  # shellcheck disable=SC2086 # empty, or one flag
  MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --manifest-path "$root/Cargo.toml" -p thermopro-ffi --release --target "$target" $features
  libs="$libs $CARGO_TARGET_DIR/$target/release/libthermopro_ffi.a"
done

mkdir -p "$out"
# shellcheck disable=SC2086 # one path per architecture
lipo -create $libs -output "$out/libthermopro_ffi.a.new"
if cmp -s "$out/libthermopro_ffi.a.new" "$out/libthermopro_ffi.a" 2>/dev/null; then
  rm "$out/libthermopro_ffi.a.new"
else
  mv "$out/libthermopro_ffi.a.new" "$out/libthermopro_ffi.a"
fi

first=$(echo "$libs" | awk '{print $1}')
# The bindings come from the library just built, so they match its features.
cargo run --manifest-path "$root/Cargo.toml" -q -p thermopro-ffi --features bindgen --bin uniffi-bindgen -- \
  generate --library "$first" --language swift --out-dir "$out"
# Swift finds a C module by the name module.modulemap in an include path.
mv "$out/thermopro_ffiFFI.modulemap" "$out/module.modulemap"
