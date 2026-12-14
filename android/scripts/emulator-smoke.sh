#!/usr/bin/env bash
set -euo pipefail

logs=/tmp/heatplan-smoke
mkdir -p "$logs" "$logs/screenshots"
export PATH="$ANDROID_HOME/platform-tools:$PATH"
"$ANDROID_HOME/emulator/emulator" -avd heatplan-smoke -no-window -no-snapshot   -no-audio -no-boot-anim -gpu swiftshader_indirect >"$logs/emulator.log" 2>&1 &
emulator_pid=$!
trap 'adb emu kill >/dev/null 2>&1 || kill "$emulator_pid" 2>/dev/null || true' EXIT

timeout 120 adb wait-for-device
for _ in $(seq 1 90); do
  [[ "$(adb shell getprop sys.boot_completed | tr -d '\r')" != 1 ]] || break
  sleep 2
done
[[ "$(adb shell getprop sys.boot_completed | tr -d '\r')" == 1 ]]
adb shell input keyevent 82
adb install /tmp/heatplan-app/*.apk
adb install /tmp/heatplan-tests/*.apk

run_tests() {
  local screen=$1
  adb shell am instrument -w uk.vojt.denis.thermopro.monitor.test/androidx.test.runner.AndroidJUnitRunner |
    tee "$logs/$screen.log"
  grep -Eq '^OK \([1-9][0-9]* tests?\)' "$logs/$screen.log"
  for image in temperature-portrait.png history-portrait.png humidity-landscape.png; do
    adb exec-out run-as uk.vojt.denis.thermopro.monitor cat "files/$image" > "$logs/screenshots/$screen-$image"
    test -s "$logs/screenshots/$screen-$image"
  done
}

run_tests phone
adb shell wm size 1800x2400
adb shell wm density 240
run_tests tablet
