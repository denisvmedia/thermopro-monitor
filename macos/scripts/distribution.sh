#!/bin/bash
# Build a universal macOS app and optionally sign it for distribution.
# Credentials are supplied through the environment; never enable shell tracing.
set +x
set -euo pipefail
umask 077

fail() { printf '%s\n' "distribution.sh: $*" >&2; exit 1; }
require_value() {
  local name="$1" value="${!1:-}"
  [[ -n "$value" && "$value" != PLACEHOLDER_REPLACE_WITH_* ]] ||
    fail "$name is missing or still contains its setup placeholder"
}

script_action="${1:-}"
target="${2:-}"
case "$script_action" in check|build|cleanup) ;; *) fail "usage: $0 check|build {unsigned|developer-id|mac-app-store}, or $0 cleanup" ;; esac

# Each hosted-runner job has its own temporary directory. Reusing the path lets
# the workflow's always() step clean up after an interrupted build as well.
work_dir="${RUNNER_TEMP:-${TMPDIR:-/tmp}}/thermopro-distribution-${GITHUB_JOB:-local}"
keychain="$work_dir/signing.keychain-db"
cleanup() {
  if [[ -f "$work_dir/original-keychains" ]]; then
    local keychains=() item
    while IFS= read -r item; do keychains+=("$item"); done < "$work_dir/original-keychains"
    security list-keychains -d user -s "${keychains[@]}" >/dev/null 2>&1 || true
  fi
  if [[ -f "$keychain" ]]; then security delete-keychain "$keychain" >/dev/null 2>&1 || true; fi
  if [[ -f "$work_dir/installed-profile" ]]; then
    local profile
    IFS= read -r profile < "$work_dir/installed-profile"
    case "$profile" in
      "$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles/"*.provisionprofile) rm -f "$profile" ;;
    esac
  fi
  rm -rf "$work_dir"
}
if [[ "$script_action" == cleanup ]]; then cleanup; exit 0; fi

case "$target" in unsigned|developer-id|mac-app-store) ;; *) fail "unknown distribution target" ;; esac
require_value APP_VERSION
require_value APP_BUILD_NUMBER
[[ "$APP_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "APP_VERSION must have three numeric components (for example 0.1.0)"
[[ "$APP_BUILD_NUMBER" =~ ^[1-9][0-9]{0,3}(\.[0-9]{1,2}){0,2}$ ]] || fail "APP_BUILD_NUMBER must be an Apple build number (for example 42.1)"
upload="${UPLOAD_TO_APP_STORE:-false}"
[[ "$upload" == false || "$upload" == true ]] || fail "UPLOAD_TO_APP_STORE must be true or false"
[[ "$upload" == false || "$target" == mac-app-store ]] || fail "upload is supported only for mac-app-store"

bundle_id=uk.vojt.denis.thermopro-monitor
team_id=""
api_key_name=""
if [[ "$target" == developer-id ]]; then
  for name in APPLE_CERTIFICATE_BASE64 APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_TEAM_ID APPLE_API_KEY APPLE_API_KEY_ID APPLE_API_ISSUER_ID; do require_value "$name"; done
  team_id="$APPLE_TEAM_ID"
  api_key_name=APPLE_API_KEY
  api_key_id="$APPLE_API_KEY_ID"
  api_issuer_id="$APPLE_API_ISSUER_ID"
  [[ "$APPLE_SIGNING_IDENTITY" == "Developer ID Application: "*" ($team_id)" ]] || fail "APPLE_SIGNING_IDENTITY must be a Developer ID Application identity for APPLE_TEAM_ID"
elif [[ "$target" == mac-app-store ]]; then
  for name in MAS_APP_CERT_P12 MAS_APP_CERT_PASSWORD MAS_INSTALLER_CERT_P12 MAS_INSTALLER_CERT_PASSWORD MAS_PROVISIONING_PROFILE MAS_BUNDLE_ID MAS_TEAM_ID; do require_value "$name"; done
  bundle_id="$MAS_BUNDLE_ID"
  team_id="$MAS_TEAM_ID"
  [[ "$bundle_id" =~ ^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$ ]] || fail "MAS_BUNDLE_ID must be an explicit bundle identifier"
  if [[ "$upload" == true ]]; then
    for name in ASC_API_KEY ASC_API_KEY_ID ASC_API_ISSUER_ID MAS_APP_ID; do require_value "$name"; done
    [[ "$MAS_APP_ID" =~ ^[0-9]+$ ]] || fail "MAS_APP_ID must be the numeric Apple ID from App Store Connect"
    api_key_name=ASC_API_KEY
    api_key_id="$ASC_API_KEY_ID"
    api_issuer_id="$ASC_API_ISSUER_ID"
  fi
fi
if [[ "$target" != unsigned ]]; then
  [[ "$team_id" =~ ^[A-Z0-9]{10}$ ]] || fail "the Apple Team ID must have 10 uppercase letters or digits"
fi
if [[ -n "$api_key_name" ]]; then
  [[ "$api_key_id" =~ ^[A-Z0-9]{10}$ ]] || fail "the App Store Connect API key ID must have 10 uppercase letters or digits"
  [[ "$api_issuer_id" =~ ^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$ ]] || fail "the App Store Connect issuer ID must be a UUID"
fi
if [[ "$script_action" == check ]]; then
  printf 'Configuration is complete for %s. Certificate and profile contents are checked before compilation.\n' "$target"
  exit 0
fi

[[ "$(uname -s)" == Darwin ]] || fail "build requires macOS and Xcode"
for tool in python3 security xcodebuild xcodegen cargo rustup lipo ditto; do command -v "$tool" >/dev/null || fail "$tool is required"; done
[[ ! -e "$work_dir" ]] || fail "temporary signing directory already exists; run cleanup first"
mkdir -p "$work_dir"
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

here=$(cd "$(dirname "$0")/.." && pwd)
output="$here/dist"
mkdir -p "$output"
decode_secret() {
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
find_identity() {
  python3 - "$1" "$2" "$team_id" "${APPLE_SIGNING_IDENTITY:-}" <<'PY'
import re, sys
path, kind, team, requested = sys.argv[1:]
identities = re.findall(r'\) ([0-9A-Fa-f]{40}) "([^"]+)"', open(path).read())
prefixes = {
    "developer-id": ("Developer ID Application: ",),
    "app": ("Apple Distribution: ", "3rd Party Mac Developer Application: "),
    "installer": ("3rd Party Mac Developer Installer: ", "Mac Installer Distribution: "),
}[kind]
matches = [(digest, name) for digest, name in identities
           if name.startswith(prefixes) and name.endswith(f" ({team})")
           and (kind != "developer-id" or name == requested)]
if len(matches) != 1:
    raise SystemExit(f"Expected exactly one valid {kind} identity with a private key for the configured team")
print(matches[0][1] if kind == "installer" else matches[0][0])
PY
}

app_identity=-
profile_uuid=""
if [[ "$target" != unsigned ]]; then
  security list-keychains -d user | python3 -c 'import sys; print("\n".join(line.strip().strip("\"") for line in sys.stdin if line.strip()))' > "$work_dir/original-keychains"
  keychain_password=$(openssl rand -hex 32)
  security create-keychain -p "$keychain_password" "$keychain"
  security set-keychain-settings -lut 21600 "$keychain"
  security unlock-keychain -p "$keychain_password" "$keychain"
  keychains=()
  while IFS= read -r item; do keychains+=("$item"); done < "$work_dir/original-keychains"
  security list-keychains -d user -s "$keychain" "${keychains[@]}"
  if [[ "$target" == developer-id ]]; then
    decode_secret APPLE_CERTIFICATE_BASE64 "$work_dir/app.p12"
    app_password="$APPLE_CERTIFICATE_PASSWORD"
  else
    decode_secret MAS_APP_CERT_P12 "$work_dir/app.p12"
    app_password="$MAS_APP_CERT_PASSWORD"
    decode_secret MAS_INSTALLER_CERT_P12 "$work_dir/installer.p12"
    security import "$work_dir/installer.p12" -k "$keychain" -P "$MAS_INSTALLER_CERT_PASSWORD" -T /usr/bin/productbuild -T /usr/bin/productsign >/dev/null
  fi
  security import "$work_dir/app.p12" -k "$keychain" -P "$app_password" -T /usr/bin/codesign >/dev/null
  security set-key-partition-list -S apple-tool:,apple: -k "$keychain_password" "$keychain" >/dev/null
  unset app_password keychain_password
  # Include rejected identities to explain signing setup failures in the job log.
  security find-identity -p codesigning "$keychain" || true
  security find-certificate -a -Z "$keychain" || true
  security find-identity -v -p codesigning "$keychain" > "$work_dir/app-identities"
  if [[ "$target" == developer-id ]]; then
    app_identity=$(find_identity "$work_dir/app-identities" developer-id)
  else
    app_identity=$(find_identity "$work_dir/app-identities" app)
    security find-identity -v "$keychain" > "$work_dir/all-identities"
    installer_identity=$(find_identity "$work_dir/all-identities" installer)
    decode_secret MAS_PROVISIONING_PROFILE "$work_dir/profile.provisionprofile"
    security cms -D -i "$work_dir/profile.provisionprofile" -o "$work_dir/profile.plist"
    profile_uuid=$(python3 - "$work_dir/profile.plist" "$team_id" "$bundle_id" "$app_identity" <<'PY'
import datetime, hashlib, plistlib, re, sys
path, team, bundle, certificate = sys.argv[1:]
with open(path, "rb") as stream:
    profile = plistlib.load(stream)
def require(condition, message):
    if not condition:
        raise SystemExit("Provisioning profile: " + message)
entitlements = profile.get("Entitlements", {})
expiry = profile.get("ExpirationDate")
require(isinstance(expiry, datetime.datetime) and expiry > datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None), "expired or missing expiry date")
require(team in profile.get("TeamIdentifier", []), "team does not match MAS_TEAM_ID")
require(entitlements.get("com.apple.developer.team-identifier") == team, "team entitlement does not match MAS_TEAM_ID")
app_id = entitlements.get("com.apple.application-identifier", "")
require(app_id in [prefix + "." + bundle for prefix in profile.get("ApplicationIdentifierPrefix", [])], "App ID does not match MAS_BUNDLE_ID")
require("OSX" in profile.get("Platform", []) or "macOS" in profile.get("Platform", []), "not a macOS profile")
require(not profile.get("ProvisionedDevices") and not profile.get("ProvisionsAllDevices"), "not a Mac App Store distribution profile")
require(not entitlements.get("get-task-allow") and not entitlements.get("com.apple.security.get-task-allow"), "development profile cannot sign a distribution build")
require(certificate.upper() in [hashlib.sha1(der).hexdigest().upper() for der in profile.get("DeveloperCertificates", [])], "does not include the imported app signing certificate")
uuid = profile.get("UUID", "")
require(re.fullmatch(r"[0-9A-Fa-f-]{36}", uuid), "invalid UUID")
print(uuid)
PY
)
    profile_dir="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
    mkdir -p "$profile_dir"
    installed_profile="$profile_dir/$profile_uuid.provisionprofile"
    [[ ! -e "$installed_profile" ]] || fail "the provisioning profile already exists on this machine; use a clean runner"
    printf '%s\n' "$installed_profile" > "$work_dir/installed-profile"
    cp "$work_dir/profile.provisionprofile" "$installed_profile"
  fi
fi
if [[ -n "$api_key_name" ]]; then
  api_key_file="$work_dir/AuthKey_$api_key_id.p8"
  printf '%s\n' "${!api_key_name}" > "$api_key_file"
  openssl pkey -in "$api_key_file" -passin pass: -noout >/dev/null 2>&1 || fail "$api_key_name is not a valid unencrypted private key"
fi

# The generated Swift file must exist when XcodeGen resolves its optional source.
rustup target add aarch64-apple-darwin x86_64-apple-darwin
ARCHS="arm64 x86_64" bash "$here/scripts/rust.sh"
(cd "$here" && xcodegen generate)
cp "$here/ThermoProMonitor/Info.plist" "$work_dir/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $APP_VERSION" "$work_dir/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $APP_BUILD_NUMBER" "$work_dir/Info.plist"
if [[ "$target" == mac-app-store && -n "${MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE:-}" ]]; then
  plutil -replace ITSAppUsesNonExemptEncryption -bool YES "$work_dir/Info.plist"
  plutil -replace ITSEncryptionExportComplianceCode -string "$MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE" "$work_dir/Info.plist"
fi
signing_flags=""
if [[ "$target" != unsigned ]]; then signing_flags="--timestamp --keychain $keychain"; fi
xcodebuild -project "$here/ThermoProMonitor.xcodeproj" -scheme ThermoProMonitor \
  -configuration Release -derivedDataPath "$here/build/distribution" \
  -destination 'generic/platform=macOS' \
  ARCHS="arm64 x86_64" ONLY_ACTIVE_ARCH=NO \
  INFOPLIST_FILE="$work_dir/Info.plist" PRODUCT_BUNDLE_IDENTIFIER="$bundle_id" \
  CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY="$app_identity" \
  DEVELOPMENT_TEAM="$team_id" PROVISIONING_PROFILE_SPECIFIER="$profile_uuid" \
  ENABLE_HARDENED_RUNTIME=YES OTHER_CODE_SIGN_FLAGS="$signing_flags" \
  build

app="$here/build/distribution/Build/Products/Release/HeatPlan.app"
[[ -d "$app" ]] || fail "Xcode did not produce the expected app bundle"
architectures=$(lipo -archs "$app/Contents/MacOS/HeatPlan")
[[ "$architectures" == "arm64 x86_64" || "$architectures" == "x86_64 arm64" ]] ||
  fail "the app must contain arm64 and x86_64"
# The signing files need a private umask. The exported app and its archive
# must be readable by the user who installs them.
chmod -R a+rX,go-w "$app"
if [[ "$target" == mac-app-store ]]; then
  xattr -rsd com.apple.quarantine "$app"
fi
codesign --verify --deep --strict --verbose=2 "$app"
# Exercise these commands in PR builds too; ad-hoc signatures have no
# certificate chain, so only distribution builds check its contents below.
codesign --display --extract-certificates="$work_dir/signed-" "$app"
codesign --display --entitlements - --xml "$app" > "$work_dir/signed-entitlements.plist"
if [[ "$target" != unsigned ]]; then
  python3 - "$work_dir" "$app_identity" "$target" <<'PY'
import hashlib, pathlib, plistlib, sys
directory, identity, target = sys.argv[1:]
directory = pathlib.Path(directory)
if hashlib.sha1((directory / "signed-0").read_bytes()).hexdigest().upper() != identity.upper():
    raise SystemExit("The built app was not signed with the selected certificate")
entitlements = plistlib.loads((directory / "signed-entitlements.plist").read_bytes())
if entitlements.get("get-task-allow") or entitlements.get("com.apple.security.get-task-allow"):
    raise SystemExit("The distribution app has a debugging entitlement")
if target == "mac-app-store":
    profile = plistlib.loads((directory / "profile.plist").read_bytes())["Entitlements"]
    for key in ("com.apple.application-identifier", "com.apple.developer.team-identifier"):
        if entitlements.get(key) != profile.get(key):
            raise SystemExit("The signed app does not match the provisioning profile: " + key)
    if entitlements.get("com.apple.security.app-sandbox") is not True:
        raise SystemExit("The Mac App Store app must enable App Sandbox")
PY
fi
artifact_base="$output/ThermoPro-Monitor-$APP_VERSION-$APP_BUILD_NUMBER"
if [[ "$target" == mac-app-store ]]; then
  if [[ -n "${MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE:-}" ]]; then
    app_info="$app/Contents/Info.plist"
    [[ "$(plutil -extract ITSAppUsesNonExemptEncryption raw -expect bool "$app_info")" == true ]] ||
      fail "the built app is missing the export compliance declaration"
    [[ "$(plutil -extract ITSEncryptionExportComplianceCode raw -expect string "$app_info")" == "$MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE" ]] ||
      fail "the built app does not contain the configured export compliance code"
  fi
  cmp "$app/Contents/embedded.provisionprofile" "$work_dir/profile.provisionprofile" || fail "Xcode did not embed the expected provisioning profile"
  package="$artifact_base-mac-app-store.pkg"
  (umask 022; productbuild --sign "$installer_identity" --keychain "$keychain" --component "$app" /Applications "$package")
  pkgutil --check-signature "$package"
  python3 "$here/scripts/check-app-store-package.py" "$package"
  if [[ "$upload" == true ]]; then
    python3 - "$app" <<'PY'
import pathlib, plistlib, sys
contents = pathlib.Path(sys.argv[1]) / "Contents"
info = plistlib.loads((contents / "Info.plist").read_bytes())
copyright = info.get("NSHumanReadableCopyright")
if not isinstance(copyright, str) or not copyright.strip():
    raise SystemExit("App Store upload requires NSHumanReadableCopyright in the app's Info.plist")
resources = contents / "Resources"
icon_file = info.get("CFBundleIconFile", "")
icon_name = info.get("CFBundleIconName", "")
def nonempty(path):
    return path.is_file() and path.stat().st_size > 0
loose_icon = isinstance(icon_file, str) and bool(icon_file.strip()) and pathlib.Path(icon_file).name == icon_file and (
    nonempty(resources / icon_file) or nonempty(resources / (icon_file + ".icns")))
asset_icon = isinstance(icon_name, str) and bool(icon_name.strip()) and nonempty(resources / "Assets.car")
if not (loose_icon or asset_icon):
    raise SystemExit("App Store upload requires an app icon configured in Info.plist and included in the app's Resources")
PY
    API_PRIVATE_KEYS_DIR="$work_dir" xcrun altool --validate-app -f "$package" \
      --type osx --apiKey "$api_key_id" --apiIssuer "$api_issuer_id"
    API_PRIVATE_KEYS_DIR="$work_dir" xcrun altool --upload-package "$package" \
      --type osx --apple-id "$MAS_APP_ID" --bundle-id "$bundle_id" \
      --bundle-short-version-string "$APP_VERSION" --bundle-version "$APP_BUILD_NUMBER" \
      --apiKey "$api_key_id" --apiIssuer "$api_issuer_id"
  fi
elif [[ "$target" == developer-id ]]; then
  ditto -c -k --sequesterRsrc --keepParent "$app" "$work_dir/notarization.zip"
  notary_status=0
  xcrun notarytool submit "$work_dir/notarization.zip" --key "$api_key_file" \
    --key-id "$api_key_id" --issuer "$api_issuer_id" --wait --timeout 30m \
    --output-format json > "$work_dir/notarization.json" || notary_status=$?
  python3 - "$work_dir/notarization.json" <<'PY'
import json, sys
with open(sys.argv[1]) as stream:
    result = json.load(stream)
if result.get("status") != "Accepted":
    raise SystemExit("Notarization was not accepted; submission " + str(result.get("id", "unknown")) + ", status " + str(result.get("status", "unknown")))
print("Apple notarization accepted the app.")
PY
  [[ "$notary_status" == 0 ]] || fail "notarytool failed with exit status $notary_status"
  xcrun stapler staple "$app"
  xcrun stapler validate "$app"
  spctl --assess --type execute --verbose=2 "$app"
  ditto -c -k --sequesterRsrc --keepParent "$app" "$artifact_base-developer-id.zip"
else
  ditto -c -k --sequesterRsrc --keepParent "$app" "$artifact_base-unsigned.zip"
fi
printf 'Completed %s build %s (%s). Artifacts: %s\n' "$target" "$APP_VERSION" "$APP_BUILD_NUMBER" "$output"
