#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 3 ]]; then
    printf 'Usage: %s <older.apk> <newer.apk> <androidTest.apk>\n' "$0" >&2
    exit 2
fi

: "${HEATPLAN_ANDROID_VERSION_CODE:?Missing original APK version code}"
app=uk.vojt.denis.thermopro.monitor
runner="$app.test/androidx.test.runner.AndroidJUnitRunner"

# The old signer belongs to a disposable CI install. Only replace it on the smoke AVD.
avd=$(adb emu avd name | tr -d '\r')
[[ "${avd%%$'\n'*}" == heatplan-smoke ]]

adb uninstall "$app.test"
adb uninstall "$app"
adb install "$1"
adb install "$3"

check_version() {
    local package_info
    package_info=$(adb shell dumpsys package "$app")
    grep -Eq "^[[:space:]]+versionCode=$1([[:space:]]|$)" <<< "$package_info"
}

check_state() {
    local method=$1 output
    output=$(adb shell am instrument -w -e class "$app.ApkUpgradeTest#$method" \
        -e heatplanApkUpgrade true "$runner" | tr -d '\r')
    printf '%s\n' "$output"
    grep -Fxq 'OK (1 test)' <<< "$output"
}

check_version "$HEATPLAN_ANDROID_VERSION_CODE"
check_state writeStateBeforeUpgrade

adb install -r "$2"
check_version "$((HEATPLAN_ANDROID_VERSION_CODE + 1))"
check_state readStateAfterUpgrade
