#!/usr/bin/env bash
set -euo pipefail

app=uk.vojt.denis.thermopro.monitor
runner="$app.test/androidx.test.runner.AndroidJUnitRunner"
logs=$1

# Permission revocation kills the app process. Keep these tests on a disposable emulator.
avd=$(adb emu avd name | tr -d '\r')
[[ "${avd%%$'\n'*}" == heatplan-smoke ]]
api=$(adb shell getprop ro.build.version.sdk | tr -d '\r')
if (( api >= 31 )); then
  permissions=(android.permission.BLUETOOTH_SCAN android.permission.BLUETOOTH_CONNECT)
  beacon=true
else
  permissions=(android.permission.ACCESS_COARSE_LOCATION android.permission.ACCESS_FINE_LOCATION)
  beacon=false
fi

run_test() {
  local method=$1
  adb shell am instrument -w -e class "$app.BluetoothPermissionTest#$method" \
    -e heatplanBluetoothPermissions true -e heatplanBleBeacon "$beacon" "$runner" |
    tr -d '\r' | tee "$logs/$method.log"
  grep -Fxq 'OK (1 test)' "$logs/$method.log"
}

run_test denyAndAllowDiscoveryFromTheSystemDialog

# Start outside instrumentation so that this is a real process death and relaunch.
adb shell am start -W -n "$app/.MainActivity"
adb shell pidof "$app"
for permission in "${permissions[@]}"; do
  adb shell pm revoke "$app" "$permission"
done
for _ in $(seq 1 20); do
  adb shell pidof "$app" >/dev/null || break
  sleep 1
done
if adb shell pidof "$app"; then
  printf 'Permission revocation did not stop the original app process.\n' >&2
  exit 1
fi

run_test reopensTheSavedSourceAfterAndroidRevokesPermission
