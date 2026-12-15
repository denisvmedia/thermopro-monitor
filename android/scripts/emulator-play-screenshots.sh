#!/usr/bin/env bash
set -euo pipefail

logs=/tmp/heatplan-play
mkdir -p "$logs/screenshots" "$ANDROID_AVD_HOME"
export PATH="$ANDROID_HOME/platform-tools:$PATH"
app=uk.vojt.denis.thermopro.monitor
avd="$ANDROID_AVD_HOME/heatplan-play.avd"
printf 'no\n' | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" create avd \
    -n heatplan-play -k "system-images;android-36;google_apis;x86_64" -d pixel_6 -p "$avd" -f
python3 - "$avd/config.ini" <<'PY'
from pathlib import Path
import sys

config = Path(sys.argv[1])
settings = {
    "hw.lcd.width": "1800",
    "hw.lcd.height": "3200",
    "hw.lcd.density": "400",
    "skin.name": "1800x3200",
    "skin.path": "_no_skin",
}
lines = [line for line in config.read_text().splitlines() if line.partition("=")[0].strip() not in settings]
lines.extend(f"{key}={value}" for key, value in settings.items())
config.write_text("\n".join(lines) + "\n")
PY

"$ANDROID_HOME/emulator/emulator" -avd heatplan-play -no-window -no-snapshot \
    -no-audio -no-boot-anim -memory 4096 -gpu swiftshader >"$logs/emulator.log" 2>&1 &
emulator_pid=$!
trap '
  timeout 12 adb logcat -d -t 450 >"$logs/logcat.log" 2>&1 || true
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
result=0
adb shell am instrument -w -e class "$app.PlayScreenshotsTest" -e heatplanPlayTablet true \
    "$app.test/androidx.test.runner.AndroidJUnitRunner" | tee "$logs/instrumentation.log" || result=1
grep -Eq '^OK \(1 test\)' "$logs/instrumentation.log" || result=1
for image in tablet-plan.png tablet-humidity.png tablet-history.png tablet-editor.png; do
    if ! adb exec-out run-as "$app" cat "files/$image" > "$logs/screenshots/$image" ||
        [[ "$(file -b --mime-type "$logs/screenshots/$image")" != image/png ]]; then
        rm -f "$logs/screenshots/$image"
        result=1
    fi
done
exit "$result"
