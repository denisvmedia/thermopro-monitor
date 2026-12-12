#!/bin/bash
# Builds the iPhone and iPad app signed for the App Store and, if asked,
# uploads it to App Store Connect, where it appears in TestFlight. The
# signing inputs come through the environment, as docs/ios-release.md says.
# Never enable shell tracing here.
#
# Usage: ios/scripts/distribution.sh check|build|cleanup
set +x
set -euo pipefail
umask 077

fail() { printf '%s\n' "distribution.sh: $*" >&2; exit 1; }
require_value() {
  local name="$1" value="${!1:-}"
  [[ -n "$value" && "$value" != PLACEHOLDER_REPLACE_WITH_* ]] ||
    fail "$name is missing or still contains its setup placeholder"
}

step="${1:-}"
# One place per job, so the workflow's last step can clean up after a
# build that was interrupted.
work="${RUNNER_TEMP:-${TMPDIR:-/tmp}}/heatplan-ios-${GITHUB_JOB:-local}"
keychain="$work/signing.keychain-db"
cleanup() {
  if [[ -f "$work/original-keychains" ]]; then
    local keychains=() item
    while IFS= read -r item; do keychains+=("$item"); done < "$work/original-keychains"
    security list-keychains -d user -s "${keychains[@]}" >/dev/null 2>&1 || true
  fi
  if [[ -f "$keychain" ]]; then security delete-keychain "$keychain" >/dev/null 2>&1 || true; fi
  if [[ -f "$work/installed-profiles" ]]; then
    local profile
    while IFS= read -r profile; do rm -f "$profile"; done < "$work/installed-profiles"
  fi
  rm -rf "$work"
}
case "$step" in
  cleanup) cleanup; exit 0 ;;
  check|build) ;;
  *) fail "usage: $0 check|build|cleanup" ;;
esac

for name in APP_VERSION APP_BUILD_NUMBER APP_BUNDLE_ID APP_TEAM_ID APP_CERT_P12 APP_CERT_PASSWORD IOS_PROVISIONING_PROFILE IOS_WIDGETS_PROVISIONING_PROFILE; do
  require_value "$name"
done
[[ "$APP_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "APP_VERSION must have three numeric components (for example 0.1.0)"
[[ "$APP_BUILD_NUMBER" =~ ^[1-9][0-9]{0,3}(\.[0-9]{1,2}){0,2}$ ]] || fail "APP_BUILD_NUMBER must be an Apple build number (for example 42.1)"
[[ "$APP_BUNDLE_ID" =~ ^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$ ]] || fail "APP_BUNDLE_ID must be a bundle identifier"
[[ "$APP_TEAM_ID" =~ ^[A-Z0-9]{10}$ ]] || fail "APP_TEAM_ID must have 10 uppercase letters or digits"
upload="${UPLOAD_TO_APP_STORE:-false}"
[[ "$upload" == false || "$upload" == true ]] || fail "UPLOAD_TO_APP_STORE must be true or false"
if [[ "$upload" == true ]]; then
  for name in ASC_API_KEY ASC_API_KEY_ID ASC_API_ISSUER_ID APP_APPLE_ID; do require_value "$name"; done
  [[ "$ASC_API_KEY_ID" =~ ^[A-Z0-9]{10}$ ]] || fail "ASC_API_KEY_ID must have 10 uppercase letters or digits"
  [[ "$ASC_API_ISSUER_ID" =~ ^[0-9A-Fa-f-]{36}$ ]] || fail "ASC_API_ISSUER_ID must be a UUID"
  [[ "$APP_APPLE_ID" =~ ^[0-9]+$ ]] || fail "APP_APPLE_ID must be the numeric Apple ID from App Store Connect"
fi
if [[ "$step" == check ]]; then
  echo "The signing inputs are complete. The build checks the certificate and the profile themselves."
  exit 0
fi

[[ ! -e "$work" ]] || fail "the temporary signing folder already exists: run cleanup first"
mkdir -p "$work"
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$here/dist"

decode() {
  python3 - "$1" "$2" <<'PY'
import base64, binascii, os, sys
name, destination = sys.argv[1:]
try:
    data = base64.b64decode("".join(os.environ[name].split()), validate=True)
    if not data:
        raise ValueError()
except (KeyError, ValueError, binascii.Error):
    raise SystemExit(f"Invalid or empty Base64 in {name}")
with open(destination, "wb") as stream:
    stream.write(data)
PY
}

# The certificate, in a keychain that lives as long as this build.
decode APP_CERT_P12 "$work/app.p12"
security list-keychains -d user | python3 -c 'import sys; print("\n".join(l.strip().strip("\"") for l in sys.stdin if l.strip()))' > "$work/original-keychains"
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
keychains=()
while IFS= read -r item; do keychains+=("$item"); done < "$work/original-keychains"
security list-keychains -d user -s "$keychain" "${keychains[@]}"
security import "$work/app.p12" -k "$keychain" -P "$APP_CERT_PASSWORD" -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple: -k "$password" "$keychain" >/dev/null
unset password
identity=$(security find-identity -v -p codesigning "$keychain" | sed -n 's/^.*) \([0-9A-F]\{40\}\) "Apple Distribution: .*/\1/p')
[[ "$identity" =~ ^[0-9A-F]{40}$ ]] || fail "APP_CERT_P12 must hold exactly one valid Apple Distribution certificate with its private key"

check_profile() {
  python3 - "$work/profile.plist" "$APP_TEAM_ID" "$2" "$identity" "$1" "group.$APP_BUNDLE_ID" <<'PY'
import datetime, hashlib, plistlib, re, sys
path, team, bundle, certificate, name, group = sys.argv[1:]
with open(path, "rb") as stream:
    p = plistlib.load(stream)
def need(condition, message):
    if not condition:
        raise SystemExit(f"{name}: {message}")
e = p.get("Entitlements", {})
need(p.get("ExpirationDate") > datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None), "expired")
need("iOS" in p.get("Platform", []), "not for iOS")
need(team in p.get("TeamIdentifier", []), "of another team")
need(e.get("application-identifier", "").split(".", 1)[-1] == bundle, "for another app")
need(not p.get("ProvisionedDevices") and not p.get("ProvisionsAllDevices"), "not of the kind App Store Connect")
need(not e.get("get-task-allow"), "a development profile")
need(group in e.get("com.apple.security.application-groups", []), f"without the app group {group}")
need(certificate in [hashlib.sha1(d).hexdigest().upper() for d in p.get("DeveloperCertificates", [])], "does not include the certificate from APP_CERT_P12")
need(re.fullmatch(r"[0-9A-Fa-f-]{36}", p.get("UUID", "")), "has no valid UUID")
print(p["UUID"])
PY
}

profiles="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
mkdir -p "$profiles"

# install_profile SECRET BUNDLE_ID: checks that the profile is for this ID,
# the store and this certificate, installs it and prints its UUID.
install_profile() {
  local file="$work/$1.mobileprovision" id installed
  decode "$1" "$file"
  security cms -D -i "$file" -o "$work/profile.plist"
  id=$(check_profile "$1" "$2") || exit 1
  installed="$profiles/$id.mobileprovision"
  [[ ! -e "$installed" ]] || fail "the provisioning profile of $2 is already installed here: use a clean runner"
  printf '%s\n' "$installed" >> "$work/installed-profiles"
  cp "$file" "$installed"
  printf '%s' "$id"
}
profile=$(install_profile IOS_PROVISIONING_PROFILE "$APP_BUNDLE_ID")
widgets_profile=$(install_profile IOS_WIDGETS_PROVISIONING_PROFILE "$APP_BUNDLE_ID.widgets")

# The generated Swift file must exist when XcodeGen reads the project.
"$here/scripts/rust.sh"
(cd "$here" && xcodegen generate)
xcodebuild -project "$here/HeatPlan.xcodeproj" -scheme HeatPlan -configuration Release \
  -destination generic/platform=iOS -derivedDataPath "$here/build/distribution" \
  -archivePath "$work/HeatPlan.xcarchive" -quiet \
  MARKETING_VERSION="$APP_VERSION" CURRENT_PROJECT_VERSION="$APP_BUILD_NUMBER" \
  APP_ID="$APP_BUNDLE_ID" CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY="$identity" \
  DEVELOPMENT_TEAM="$APP_TEAM_ID" APP_PROFILE="$profile" WIDGETS_PROFILE="$widgets_profile" \
  OTHER_CODE_SIGN_FLAGS="--keychain $keychain" HEATPLAN_PREBUILT_CORE=YES archive

python3 - "$work/export.plist" "$APP_TEAM_ID" "$APP_BUNDLE_ID" "$profile" "$widgets_profile" "$identity" <<'PY'
import plistlib, sys
path, team, bundle, profile, widgets, identity = sys.argv[1:]
with open(path, "wb") as stream:
    plistlib.dump({
        "method": "app-store-connect", "destination": "export", "teamID": team,
        "signingStyle": "manual", "signingCertificate": identity,
        "provisioningProfiles": {bundle: profile, bundle + ".widgets": widgets},
        # Keep the build number selected for this release.
        "manageAppVersionAndBuildNumber": False,
    }, stream)
PY
xcodebuild -exportArchive -archivePath "$work/HeatPlan.xcarchive" \
  -exportOptionsPlist "$work/export.plist" -exportPath "$work/export"
ipa="$here/dist/HeatPlan-$APP_VERSION-$APP_BUILD_NUMBER.ipa"
cp "$work/export/HeatPlan.ipa" "$ipa"

if [[ "$upload" == true ]]; then
  key="$work/AuthKey_$ASC_API_KEY_ID.p8"
  printf '%s\n' "$ASC_API_KEY" > "$key"
  openssl pkey -in "$key" -passin pass: -noout >/dev/null 2>&1 || fail "ASC_API_KEY is not a valid private key"
  API_PRIVATE_KEYS_DIR="$work" xcrun altool --validate-app -f "$ipa" \
    --type ios --apiKey "$ASC_API_KEY_ID" --apiIssuer "$ASC_API_ISSUER_ID"
  API_PRIVATE_KEYS_DIR="$work" xcrun altool --upload-package "$ipa" \
    --type ios --apple-id "$APP_APPLE_ID" --bundle-id "$APP_BUNDLE_ID" \
    --bundle-short-version-string "$APP_VERSION" --bundle-version "$APP_BUILD_NUMBER" \
    --apiKey "$ASC_API_KEY_ID" --apiIssuer "$ASC_API_ISSUER_ID"
fi
echo "Built HeatPlan $APP_VERSION ($APP_BUILD_NUMBER) for iOS: $ipa"
