#!/bin/sh
# Renders the app icon from Icon/icon.svg into the asset catalog, at every
# size macOS asks for. Needs rsvg-convert (brew install librsvg). The
# rendered PNGs are committed, so a build does not need it.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
set_dir="$here/ThermoProMonitor/Assets.xcassets/AppIcon.appiconset"
mkdir -p "$set_dir"
for px in 16 32 64 128 256 512 1024; do
  rsvg-convert -w "$px" -h "$px" "$here/Icon/icon.svg" -o "$set_dir/icon-$px.png"
done
