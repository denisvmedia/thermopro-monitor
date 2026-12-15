#!/usr/bin/env bash
set -euo pipefail

logs=/tmp/heatplan-smoke
mkdir -p "$logs" "$logs/screenshots"
export PATH="$ANDROID_HOME/platform-tools:$PATH"
app=uk.vojt.denis.thermopro.monitor
runner="$app.test/androidx.test.runner.AndroidJUnitRunner"
beacon_port=12345
beacon_pid=
api=${HEATPLAN_ANDROID_API:-36}
emulator_args=(-avd heatplan-smoke -no-window -no-snapshot -no-audio -no-boot-anim -gpu swiftshader)
if (( api >= 31 )); then
  emulator_args+=(-netsim-args "--hci-port $beacon_port")
fi
"$ANDROID_HOME/emulator/emulator" "${emulator_args[@]}" >"$logs/emulator.log" 2>&1 &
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
[[ "$(adb shell getprop ro.build.version.sdk | tr -d '\r')" == "$api" ]]
adb shell input keyevent 82
adb install /tmp/heatplan-app/*.apk
adb install /tmp/heatplan-tests/*.apk

if (( api >= 31 )); then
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
fi

if [[ "${1:-}" == --permissions ]]; then
  bash android/scripts/emulator-bluetooth-permissions.sh "$logs"
  exit
fi

run_tests() {
  local screen=$1
  local result=0
  adb shell am instrument -w -e notClass "$app.PlayScreenshotsTest,$app.ApkUpgradeTest,$app.BluetoothPermissionTest" \
    -e heatplanBleBeacon true -e heatplanDisposableDeviceData true "$runner" |
    tee "$logs/$screen.log" || result=1
  grep -Eq '^OK \([1-9][0-9]* tests?\)' "$logs/$screen.log" || result=1
  timeout 10 adb logcat -d -s HeatPlanHistoryTest:I >"$logs/history-$screen.log" 2>&1 || true
  timeout 10 adb logcat -d -s HeatPlanPowerTest:I HeatPlanBluetooth:D >"$logs/power-$screen.log" 2>&1 || result=1
  for phase in collecting doze stopped; do
    grep -Fq "phase=$phase cpu_ms=" "$logs/power-$screen.log" || result=1
  done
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

screen=${HEATPLAN_EMULATOR_LAYOUT:-phone}
result=0
run_tests "$screen" || result=1
if [[ "$screen" == phone ]]; then
  bash android/scripts/emulator-apk-upgrade.sh \
    /tmp/heatplan-upgrade/older.apk /tmp/heatplan-upgrade/newer.apk /tmp/heatplan-upgrade/tests.apk \
    2>&1 | tee "$logs/upgrade.log" || result=1
fi
exit "$result"
