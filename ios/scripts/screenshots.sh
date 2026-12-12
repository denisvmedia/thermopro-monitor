#!/bin/sh
# Takes pictures of the app in the simulators of an iPhone and an iPad, with
# the example home, and runs the tests in UITests there. Needs Xcode with an iOS simulator, xcodegen and rustup
# with the targets aarch64-apple-ios and aarch64-apple-ios-sim.
#
# Usage: ios/scripts/screenshots.sh OUT_DIR
set -eu
cd "$(dirname "$0")/../.."
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
bundle=uk.vojt.denis.thermopro-monitor
server=""
phone=""
pad=""

finish() {
  for p in $server; do kill "$p" 2>/dev/null || true; done
  for d in $phone $pad; do xcrun simctl delete "$d" 2>/dev/null || true; done
}
trap finish EXIT

# A server with air conditioners, for the one screen the example lacks.
port=18112
plain_port=18113
cargo build --locked
python3 macos/scripts/demo/seed.py "$work/demo.db" >/dev/null
cp "$work/demo.db" "$work/plain.db"
python3 macos/scripts/demo/fake.py &
server=$!
target/debug/thermopro-monitor --database-url "sqlite://$work/demo.db" \
  --config examples/config.json --scanner http://127.0.0.1:19502 \
  --aircon-url http://127.0.0.1:19502 --control open --listen "127.0.0.1:$port" \
  >"$work/server.log" 2>&1 &
server="$server $!"
target/debug/thermopro-monitor --database-url "sqlite://$work/plain.db" \
  --config examples/config.json --scanner http://127.0.0.1:19502 \
  --listen "127.0.0.1:$plain_port" >"$work/plain.log" 2>&1 &
server="$server $!"

(cd ios && ./scripts/rust.sh && xcodegen generate -q &&
  xcodebuild -project HeatPlan.xcodeproj -scheme HeatPlan -configuration Debug \
    -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' \
    -derivedDataPath build/xcode -quiet HEATPLAN_PREBUILT_CORE=YES build-for-testing)
app=ios/build/xcode/Build/Products/Debug-iphonesimulator/HeatPlan.app

# The newest runtime, and the largest phone and tablet it has: the store
# asks for pictures of these sizes.
runtime=$(xcrun simctl list runtimes -j | python3 -c '
import json, sys
r = [r for r in json.load(sys.stdin)["runtimes"] if r["isAvailable"] and r["platform"] == "iOS"]
print(max(r, key=lambda r: [int(x) for x in r["version"].split(".")])["identifier"])')
# The newest device of a kind, by the number in its name.
kind() {
  xcrun simctl list runtimes -j | python3 -c '
import json, re, sys
runtime, want = sys.argv[1:]
for r in json.load(sys.stdin)["runtimes"]:
    if r["identifier"] == runtime:
        found = [(int(m[1]), d["identifier"]) for d in r["supportedDeviceTypes"] if (m := re.search(want, d["name"]))]
        print(max(found)[1])' "$runtime" "$1"
}
start() {
  id=$(xcrun simctl create "$1" "$(kind "$2")" "$runtime")
  xcrun simctl bootstatus "$id" -b >/dev/null
  xcrun simctl status_bar "$id" override --time 9:41 --batteryState charged --batteryLevel 100 --wifiBars 3 --cellularBars 4
  xcrun simctl install "$id" "$app"
  echo "$id"
}

# shot DEVICE NAME SCREEN [ARGS...]: opens that screen, waits until the app
# says it is complete, and captures it.
shot() {
  device=$1
  name=$2
  screen=$3
  shift 3
  ready="$(xcrun simctl get_app_container "$device" "$bundle" data)/tmp/picture-ready"
  rm -f "$ready"
  xcrun simctl launch --terminate-running-process "$device" "$bundle" -picture "$screen" -degrees celsius "$@" >/dev/null
  i=0
  until [ -e "$ready" ]; do
    i=$((i + 1))
    if [ "$i" -gt 120 ]; then
      echo "$name: the app did not get ready" >&2
      xcrun simctl io "$device" screenshot "$out/$name-failed.png" >/dev/null 2>&1 || true
      find "$HOME/Library/Logs/DiagnosticReports" -name 'HeatPlan*' -exec head -c 6000 {} \; 2>/dev/null || true
      exit 1
    fi
    sleep 1
  done
  xcrun simctl io "$device" screenshot "$out/$name.png" >/dev/null 2>&1
  echo "$name"
}

# taps DEVICE: the tests that use the app as a person does. They can also
# turn the device, which simctl cannot, so they take the wide pictures.
taps() {
  xcrun simctl uninstall "$1" "$bundle"
  (cd ios && TEST_RUNNER_PICTURES="$out" TEST_RUNNER_CONFIG="$config" \
    TEST_RUNNER_HEATPLAN_WITH_AC="http://127.0.0.1:$port" \
    TEST_RUNNER_HEATPLAN_WITHOUT_AC="http://127.0.0.1:$plain_port" \
    xcodebuild -project HeatPlan.xcodeproj -scheme HeatPlan -configuration Debug \
    -destination "id=$1" -derivedDataPath build/xcode \
    -resultBundlePath "$out/tests-$1.xcresult" test-without-building >"$work/tests.log" 2>&1) || {
    grep -E "error:|Test Case|failed" "$work/tests.log" | tail -60 >&2
    failed=yes
  }
  grep -E "^Test Case.*(passed|failed)" "$work/tests.log" || true
  xcrun simctl install "$1" "$app"
}
failed=""

config=$(base64 <examples/config.json | tr -d '\n')
served="-source server -serverURL http://127.0.0.1:$port"
phone=$(start heatplan-phone 'iPhone (\d+) Pro Max')
shot "$phone" phone-welcome welcome
shot "$phone" phone-home home
shot "$phone" phone-home-dark home -appearance dark
shot "$phone" phone-humidity humidity
shot "$phone" phone-room room
shot "$phone" phone-room-dark room -appearance dark
shot "$phone" phone-chart chart
shot "$phone" phone-editor editor -pictureConfig "$config"
shot "$phone" phone-settings settings
shot "$phone" phone-free free
shot "$phone" phone-widgets widgets
shot "$phone" phone-widgets-dark widgets -appearance dark
# shellcheck disable=SC2086 # several arguments
shot "$phone" phone-ac ac $served
taps "$phone"
# The largest text a person can choose without the accessibility sizes.
xcrun simctl ui "$phone" content_size extra-extra-extra-large
shot "$phone" phone-large-text home
# One simulator at a time: both are too much for a runner.
xcrun simctl delete "$phone"
phone=""

pad=$(start heatplan-pad 'iPad Pro 13-inch \(M(\d+)\)')
shot "$pad" pad-home home
shot "$pad" pad-room room
shot "$pad" pad-welcome welcome
taps "$pad"
[ -z "$failed" ] || exit 1
