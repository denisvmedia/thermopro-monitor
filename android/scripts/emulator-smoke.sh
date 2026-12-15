#!/usr/bin/env bash
set -euo pipefail

logs=/tmp/heatplan-smoke
mkdir -p "$logs" "$logs/screenshots" "$logs/play-screenshots"
export PATH="$ANDROID_HOME/platform-tools:$PATH"
app=uk.vojt.denis.thermopro.monitor
runner="$app.test/androidx.test.runner.AndroidJUnitRunner"
beacon_port=12345
beacon_pid=
"$ANDROID_HOME/emulator/emulator" -avd heatplan-smoke -no-window -no-snapshot \
  -no-audio -no-boot-anim -gpu swiftshader_indirect -netsim-args "--hci-port $beacon_port" >"$logs/emulator.log" 2>&1 &
emulator_pid=$!
trap '
  if [[ -n "$beacon_pid" ]]; then kill "$beacon_pid" 2>/dev/null || true; fi
  timeout 10 adb logcat -d -t 350 > "$logs/logcat.log" 2>&1 || true
  adb emu kill >/dev/null 2>&1 || kill "$emulator_pid" 2>/dev/null || true
' EXIT

adb start-server
for _ in $(seq 1 90); do
  if ! kill -0 "$emulator_pid" 2>/dev/null; then
    tail -40 "$logs/emulator.log"
    exit 1
  fi
  [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" != 1 ]] || break
  sleep 2
done
[[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]
adb shell input keyevent 82
adb install /tmp/heatplan-app/*.apk
adb install /tmp/heatplan-tests/*.apk

# Exercise the Android BLE callback with a synthetic frame over the emulator's HCI port.
python3 android/scripts/thermometer-beacon.py "$beacon_port" >"$logs/beacon.log" 2>&1 &
beacon_pid=$!
for _ in $(seq 1 40); do
  grep -Fxq 'Virtual thermometer advertising' "$logs/beacon.log" && break
  kill -0 "$beacon_pid" 2>/dev/null || break
  sleep 1
done
cat "$logs/beacon.log"
grep -Fxq 'Virtual thermometer advertising' "$logs/beacon.log"
adb shell cmd bluetooth_manager enable

run_tests() {
  local screen=$1
  local result=0
  adb shell am instrument -w -e notClass "$app.PlayScreenshotsTest" \
    -e heatplanBleBeacon true -e heatplanDisposableDeviceData true "$runner" |
    tee "$logs/$screen.log" || result=1
  grep -Eq '^OK \([1-9][0-9]* tests?\)' "$logs/$screen.log" || result=1
  for image in temperature-portrait.png history-portrait.png humidity-landscape.png history-expanded.png plan-editor.png server-air-conditioner.png background-collection.png; do
    if ! adb exec-out run-as "$app" cat "files/$image" > "$logs/screenshots/$screen-$image" ||
      [[ "$(file -b --mime-type "$logs/screenshots/$screen-$image")" != image/png ]]; then
      rm -f "$logs/screenshots/$screen-$image"
      result=1
    fi
  done
  if [[ $result != 0 ]]; then
    if ! adb exec-out run-as "$app" cat files/plan-editor-failure.png > "$logs/screenshots/$screen-plan-editor-failure.png" ||
      [[ "$(file -b --mime-type "$logs/screenshots/$screen-plan-editor-failure.png")" != image/png ]]; then
      rm -f "$logs/screenshots/$screen-plan-editor-failure.png"
    fi
  fi
  return "$result"
}

run_play_screenshots() {
  local layout=$1 size=$2 density=$3
  shift 3
  adb shell pm clear "$app" || return 1
  adb shell wm size "$size" || return 1
  adb shell wm density "$density" || return 1
  adb shell am instrument -w -e class "$app.PlayScreenshotsTest" -e heatplanPlayLayout "$layout" "$runner" |
    tee "$logs/play-$layout.log" || return 1
  grep -Eq '^OK \(1 test\)' "$logs/play-$layout.log" || return 1
  local image
  for image in "$@"; do
    adb exec-out run-as "$app" cat "files/$image" > "$logs/play-screenshots/$image" || return 1
    [[ "$(file -b --mime-type "$logs/play-screenshots/$image")" == image/png ]] || return 1
  done
}

result=0
run_tests phone || result=1
adb shell pm clear "$app"
adb shell wm size 1800x2400
adb shell wm density 240
run_tests tablet || result=1
run_play_screenshots phone 1080x1920 360 phone-plan.png phone-history.png || result=1
run_play_screenshots tablet 1800x3200 400 tablet-plan.png tablet-humidity.png tablet-history.png tablet-editor.png || result=1
exit "$result"
