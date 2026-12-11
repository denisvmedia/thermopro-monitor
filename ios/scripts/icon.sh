#!/bin/sh
# Renders the app icon for iOS from the Mac's icon.svg: the same drawing on
# the whole square, because iOS cuts the corners itself. The store takes no
# transparency. Needs rsvg-convert and magick. The PNGs are committed, so a
# build does not need this.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
assets="$here/HeatPlan/Assets.xcassets"
svg=$(mktemp)
trap 'rm -f "$svg"' EXIT
# The Mac's shape is the 824 points in the middle of 1024.
sed -e '1s/viewBox="0 0 1024 1024"/viewBox="100 100 824 824"/' -e 's/height="824" rx="185"/height="824"/' "$here/../macos/Icon/icon.svg" >"$svg"
mkdir -p "$assets/AppIcon.appiconset" "$assets/Logo.imageset"
rsvg-convert -w 1024 -h 1024 "$svg" | magick - -alpha off "PNG24:$assets/AppIcon.appiconset/icon.png"
rsvg-convert -w 252 -h 252 "$svg" | magick - -alpha off "PNG24:$assets/Logo.imageset/logo.png"
