#!/bin/sh
# Checks that an app is the standalone build: no network entitlement, no
# HTTP client and no WebKit in it. Without an argument it builds the
# AppStore configuration first.
#
# Usage: macos/scripts/check-standalone.sh [PATH/TO/ThermoPro Monitor.app]
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
app=${1:-}
if [ -z "$app" ]; then
  (cd "$here" && STANDALONE=YES ./scripts/rust.sh && xcodegen generate >/dev/null &&
    xcodebuild -project ThermoProMonitor.xcodeproj -scheme ThermoProMonitor \
      -configuration AppStore -derivedDataPath build/standalone build -quiet)
  app="$here/build/standalone/Build/Products/AppStore/ThermoPro Monitor.app"
fi
bin="$app/Contents/MacOS/ThermoPro Monitor"
fail() { echo "check-standalone: $*" >&2; exit 1; }

codesign -d --entitlements - --xml "$app" > "${TMPDIR:-/tmp}/standalone-entitlements.plist" 2>/dev/null
grep -q 'com.apple.security.app-sandbox' "${TMPDIR:-/tmp}/standalone-entitlements.plist" || fail "no App Sandbox"
if grep -q 'com.apple.security.network' "${TMPDIR:-/tmp}/standalone-entitlements.plist"; then
  fail "the app may use the network"
fi
if otool -L "$bin" | grep -q WebKit; then fail "the app links WebKit"; fi
for word in reqwest hyper oauth2; do
  if strings "$bin" | grep -q "$word"; then fail "the app has $word in it"; fi
done
echo "standalone: $app"
