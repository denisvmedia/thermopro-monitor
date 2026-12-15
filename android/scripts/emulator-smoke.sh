#!/usr/bin/env bash
set -euo pipefail

logs=/tmp/heatplan-smoke
mkdir -p "$logs" "$logs/screenshots"
export PATH="$ANDROID_HOME/platform-tools:$PATH"
"$ANDROID_HOME/emulator/emulator" -avd heatplan-smoke -no-window -no-snapshot \
  -no-audio -no-boot-anim -gpu swiftshader_indirect >"$logs/emulator.log" 2>&1 &
emulator_pid=$!
trap '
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

run_tests() {
  local screen=$1
  local app=uk.vojt.denis.thermopro.monitor
  local result=0
  adb shell am instrument -w "$app.test/androidx.test.runner.AndroidJUnitRunner" |
    tee "$logs/$screen.log" || result=1
  grep -Eq '^OK \([1-9][0-9]* tests?\)' "$logs/$screen.log" || result=1
  for image in temperature-portrait.png history-portrait.png humidity-landscape.png history-expanded.png plan-editor.png server-air-conditioner.png; do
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

result=0
run_tests phone || result=1
adb shell pm clear uk.vojt.denis.thermopro.monitor
adb shell wm size 1800x2400
adb shell wm density 240
run_tests tablet || result=1
exit "$result"
