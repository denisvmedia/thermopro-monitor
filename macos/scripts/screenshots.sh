#!/bin/sh
# Takes the Mac app's screenshots for the docs from the screen, against a
# local server with made-up readings of the example flat (scripts/demo).
# Needs screen recording for the shell, as GitHub's macOS runners have it.
#
# Usage: macos/scripts/screenshots.sh [OUT_DIR]   (default docs/screenshots)
set -eu
cd "$(dirname "$0")/../.."
out=${1:-docs/screenshots}
mkdir -p "$out"
work=$(mktemp -d)
port=18111

cargo build --locked
python3 macos/scripts/demo/seed.py "$work/demo.db" >/dev/null
python3 macos/scripts/demo/fake.py &
fake=$!
target/debug/thermopro-monitor --database-url "sqlite://$work/demo.db" \
  --config examples/config.json --scanner http://127.0.0.1:19502 \
  --aircon-url http://127.0.0.1:19502 --control open --listen "127.0.0.1:$port" \
  >"$work/server.log" 2>&1 &
server=$!
trap 'kill $fake $server 2>/dev/null || true' EXIT

(cd macos && ./scripts/rust.sh && xcodegen generate >/dev/null &&
  xcodebuild -project ThermoProMonitor.xcodeproj -scheme ThermoProMonitor \
    -configuration Debug -derivedDataPath build/xcode build -quiet)
app="macos/build/xcode/Build/Products/Debug/HeatPlan.app/Contents/MacOS/HeatPlan"

i=0
until curl -fs "http://127.0.0.1:$port/api/sensors" >/dev/null; do
  i=$((i + 1))
  [ "$i" -lt 60 ] || { cat "$work/server.log"; exit 1; }
  sleep 1
done

# shot NAME KIND [ARGS...]: opens the window or the panel and captures it.
shot() {
  name=$1
  kind=$2
  shift 2
  log="$work/$name.log"
  "$app" -source server -serverURL "http://127.0.0.1:$port" -appearance dark -menuTemperature YES -menuHumidity YES \
    -snapshot "$name.png" -snapshotScreen "$kind" "$@" >"$log" 2>&1 &
  pid=$!
  i=0
  until grep -qE '^(window|region) ' "$log"; do
    i=$((i + 1))
    [ "$i" -lt 60 ] || { cat "$log"; kill "$pid"; exit 1; }
    sleep 1
  done
  id=$(sed -n 's/^window //p' "$log" | head -n 1)
  region=$(sed -n 's/^region //p' "$log" | head -n 1)
  if [ -n "$region" ]; then
    screencapture -x -R "$region" "$out/$name.png"
  elif [ -n "$id" ] && [ "$id" != none ]; then
    screencapture -x -o -l "$id" "$out/$name.png"
  else
    echo "$name: no window"
    kill "$pid"
    exit 1
  fi
  kill "$pid"
  wait "$pid" 2>/dev/null || true
  echo "$out/$name.png"
}

shot mac-window window -snapshotDevice sensor:A1B2
shot mac-popover popover -snapshotDevice sensor:A1B2
shot mac-chart chart -snapshotDevice sensor:A1B2 -snapshotHover 0.4
shot mac-welcome welcome
shot mac-about about
shot mac-editor-first editor -snapshotConfig "$(printf '{}' | base64)"
# As on a small laptop.
shot mac-small-window window -snapshotSize 1180x640 -snapshotDevice sensor:A1B2
shot mac-small-editor editor -snapshotSize 1180x640 -snapshotConfig "$(printf '{}' | base64)"
for tab in general weather menuBar advanced; do
  shot "mac-settings-$tab" settings -settingsTab "$tab"
done
# The free version, and what there is to buy. The price comes from the
# App Store, which a build like this one does not have.
shot mac-free-window window -snapshotFree YES
shot mac-free-settings settings -snapshotFree YES -settingsTab general
shot mac-full-version full -snapshotFree YES -settingsTab general
# The fake services answer on this port, but are no thermopro-monitor.
shot mac-settings-refused settings -settingsTab advanced -snapshotServer http://127.0.0.1:19502
shot mac-editor editor -snapshotConfig "$(base64 < examples/config.json | tr -d '\n')"
