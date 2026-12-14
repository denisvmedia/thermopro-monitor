# Signing the macOS app

The macOS app can be built and run on your own Mac without any of this:
a local build is signed ad hoc, and macOS runs it after you allow it once.
This guide is for the two ways of giving the app to other people:

- **Mac App Store**: the app is signed for the store and uploaded to App
  Store Connect.
- **Direct download**: the app is signed with Developer ID, notarized by
  Apple, and downloaded as a ZIP from GitHub Actions. You can attach that
  ZIP to a GitHub release. The purchase of the full version works only in an
  app from the App Store, so this one stays the free version.

Both need a paid Apple Developer account. Once signing is set up, follow the
[Mac App Store release checklist](#mac-app-store-release-checklist) for each
release. See [Renewing](#renewing) when a certificate or key expires.

The CI secrets follow the same layout as stokaro/arcforge.

## What you end up with

| Where | Name | What it holds |
|---|---|---|
| Environment `mac-app-store` | `MAS_APP_CERT_P12` | Apple Distribution certificate, `.p12`, Base64 |
| | `MAS_APP_CERT_PASSWORD` | the password of that `.p12` |
| | `MAS_INSTALLER_CERT_P12` | Mac Installer Distribution certificate, `.p12`, Base64 |
| | `MAS_INSTALLER_CERT_PASSWORD` | the password of that `.p12` |
| | `MAS_PROVISIONING_PROFILE` | Mac App Store Connect profile, `.provisionprofile`, Base64 |
| | `ASC_API_KEY` | App Store Connect API key: the `.p8` file's text as it is, **not** Base64 |
| | `ASC_API_KEY_ID` | the key's ID, 10 characters |
| | `ASC_API_ISSUER_ID` | the issuer ID, a UUID |
| | variable `MAS_BUNDLE_ID` | `uk.vojt.denis.thermopro-monitor` |
| | variable `MAS_TEAM_ID` | your Team ID, 10 characters |
| | variable `MAS_APP_ID` | the numeric Apple ID from App Store Connect; needed only for upload |
| | variable `MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE` | optional code issued by Apple after it approves the export documentation |
| Repository | `APPLE_CERTIFICATE_BASE64` | Developer ID Application certificate, `.p12`, Base64 |
| | `APPLE_CERTIFICATE_PASSWORD` | the password of that `.p12` |
| | `APPLE_SIGNING_IDENTITY` | the certificate's name: `Developer ID Application: <name> (<Team ID>)` |
| | `APPLE_TEAM_ID` | your Team ID |
| | `APPLE_API_KEY` | App Store Connect API key, `.p8` text as it is (the same key can serve both) |
| | `APPLE_API_KEY_ID` | its ID |
| | `APPLE_API_ISSUER_ID` | the issuer ID |

The `mac-app-store` environment allows the `main` branch only. The signed
jobs in [macos-distribution.yml](../.github/workflows/macos-distribution.yml)
also require a manual run on `main`. Pull requests build an ad-hoc-signed
universal app without receiving signing secrets.

The initial setup used `PLACEHOLDER_REPLACE_WITH_<name>` values for secrets
that were not available yet. The workflow rejects both missing values and
these placeholders before installing build dependencies. A secret appearing
in GitHub's list does **not** prove that it contains a usable certificate or
key. GitHub does not expose saved secret values for copying to another
repository; use the original `.p12` and `.p8` files.

Your Team ID is shown at the top right of the developer site, after the
company name, and under
[Membership details](https://developer.apple.com/account#MembershipDetailsCard).

## 1. Register the App ID

[Identifiers → Add](https://developer.apple.com/account/resources/identifiers/add/bundleId)

1. Choose **App IDs**, then type **App**.
2. Bundle ID: **Explicit**, `uk.vojt.denis.thermopro-monitor`.
   Description: "HeatPlan". The current Apple portal lists macOS
   together with the other supported platforms on this form.
3. Leave the capabilities alone. The sandbox and Bluetooth access are
   entitlements in the app itself, not capabilities here.
4. Register.

This repository's App ID is already registered for V-Media s.r.o. Do not
register a second one. The bundle ID cannot change after the first upload
to the store.

## 2. Create the certificates

[Certificates → Add](https://developer.apple.com/account/resources/certificates/add)

You need up to three. Certificates that already exist for the same team,
for another app, can be used again: a certificate belongs to the team,
not to one app.

| Certificate | For | Secret |
|---|---|---|
| **Apple Distribution** | signing the app for the store | `MAS_APP_CERT_P12` |
| **Mac Installer Distribution** | signing the `.pkg` that is uploaded to the store | `MAS_INSTALLER_CERT_P12` |
| **Developer ID Application** | signing the app for direct download | `APPLE_CERTIFICATE_BASE64` |

For each one:

1. On your Mac, open **Keychain Access** → menu **Keychain Access →
   Certificate Assistant → Request a Certificate From a Certificate
   Authority**. Enter your email, choose **Saved to disk**, and save the
   `.certSigningRequest` file.
2. On the developer site, pick the certificate type, upload that file and
   download the `.cer`.
3. Double-click the `.cer`. It goes into Keychain Access, next to its
   private key.
4. In Keychain Access → **My Certificates**, right-click the certificate
   → **Export** → format **Personal Information Exchange (.p12)** → set a
   password. That password goes into the matching `…_PASSWORD` secret.

The `.p12` holds the private key. Keep it and its password in your
password manager, not in the repository or in Downloads.

## 3. Create the provisioning profile (store only)

[Profiles → Add](https://developer.apple.com/account/resources/profiles/add)

1. Under **Distribution**, choose **Mac App Store Connect**. Not "App
   Store Connect", which is for iOS, and not "Developer ID".
2. App ID: `uk.vojt.denis.thermopro-monitor`. If it is missing, verify that
   you selected **Mac App Store Connect**, the correct team, and the App ID
   from step 1.
3. Certificate: the **Apple Distribution** certificate from step 2. It
   has to be the same one that goes into `MAS_APP_CERT_P12`.
4. Name it, such as "HeatPlan Mac App Store", then Generate and
   Download. You get a `.provisionprofile` file.

Direct download needs no profile: the Developer ID certificate is enough.

## 4. Create the App Store Connect API key

[App Store Connect → Users and Access → Integrations → App Store Connect API](https://appstoreconnect.apple.com/access/integrations/api)

1. Reuse an existing **Team Key** if you still have its `.p8` file.
   The V-Media team already has a key named **V-Media Release Automation**.
   Otherwise add a key under **Team Keys**. **Developer** access is enough
   for this workflow's build upload and notarization; App Manager also
   works. See Apple's [upload roles](https://developer.apple.com/help/app-store-connect/manage-builds/upload-builds).
2. Download the `.p8` file. **Apple lets you download it only once.**
3. Note the **Key ID** (in the key's row) and the **Issuer ID** (above
   the table).

The CI uses the key to upload to the store and to send the app to
Apple's notary service, without a password or two-factor login. One key
can fill both `ASC_API_KEY` and `APPLE_API_KEY`.

## 5. Create the app in App Store Connect (store only)

[App Store Connect → Apps → "+" → New App](https://appstoreconnect.apple.com/apps)

Platform **macOS**, the bundle ID from step 1, a name and a SKU (any
text of your own, such as `thermopro-monitor`). An upload needs this
record. The provisioning profile does not. Copy its numeric **Apple ID**
from **App Information** into the environment variable `MAS_APP_ID`.

The [ThermoPro Monitor record](https://appstoreconnect.apple.com/apps/6845429620/distribution)
is already created with SKU `thermopro-monitor`; `MAS_APP_ID` is set to
`6845429620`. Its current state is a draft for macOS. Creating this record
does not submit a build for review.

Set the public name to **HeatPlan for ThermoPro** before submitting. It must
be free in the store; App Store Connect says so at once.

"ThermoPro" is the sensor maker's brand, and guideline 4.1(c) does not allow
another developer's brand in a name without approval. "For" a brand is
sometimes accepted and sometimes not. So the app itself is called only
"HeatPlan": if App Review refuses the name, change it to a free one without
the brand in App Store Connect, such as "HeatPlan: Room Temperatures", and
submit the same build again. Keep the brand out of the subtitle, the keywords
and the icon, and say in the description that the app works with ThermoPro
thermometers and is not made or endorsed by their maker.

## 6. Put everything into GitHub

Run these on your Mac with an authenticated `gh` CLI and the files at
hand. Replace the sample filenames with your exported files. Secret values
come from files or a prompt, so they do not end up in your shell history.
The repository already has the environment, variable values, signing
identity, Team ID, API key ID, and issuer ID configured; replace the remaining
certificate, private-key, profile, and password placeholders.

```sh
SIGNING_REPO=denisvmedia/thermopro-monitor

# Mac App Store: environment mac-app-store
base64 -i AppleDistribution.p12        | gh secret set MAS_APP_CERT_P12         -R "$SIGNING_REPO" --env mac-app-store
gh secret set MAS_APP_CERT_PASSWORD                                            -R "$SIGNING_REPO" --env mac-app-store
base64 -i MacInstallerDistribution.p12 | gh secret set MAS_INSTALLER_CERT_P12   -R "$SIGNING_REPO" --env mac-app-store
gh secret set MAS_INSTALLER_CERT_PASSWORD                                      -R "$SIGNING_REPO" --env mac-app-store
base64 -i ThermoPro_Monitor_Mac_App_Store.provisionprofile \
                                       | gh secret set MAS_PROVISIONING_PROFILE -R "$SIGNING_REPO" --env mac-app-store
gh secret set ASC_API_KEY       -R "$SIGNING_REPO" --env mac-app-store < AuthKey_XXXXXXXXXX.p8

# Direct download: repository secrets
base64 -i DeveloperIDApplication.p12 | gh secret set APPLE_CERTIFICATE_BASE64 -R "$SIGNING_REPO"
gh secret set APPLE_CERTIFICATE_PASSWORD -R "$SIGNING_REPO"
gh secret set APPLE_API_KEY              -R "$SIGNING_REPO" < AuthKey_XXXXXXXXXX.p8
```

When replacing a certificate or API key later, also update the matching
identity, Team ID, key ID, and issuer ID from the configuration table if
they have changed.

To see the exact name for `APPLE_SIGNING_IDENTITY`:

```sh
security find-identity -v -p codesigning | grep "Developer ID Application"
```

To check what is set (names and dates only; GitHub never shows values):

```sh
gh secret list -R "$SIGNING_REPO" --env mac-app-store
gh variable list -R "$SIGNING_REPO" --env mac-app-store
gh secret list -R "$SIGNING_REPO"
```

## 7. Build and verify

Open [Actions → macOS distribution](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/macos-distribution.yml)
and choose **Run workflow** on **main**:

| Input | Value |
|---|---|
| `target` | `developer-id` for direct download, or `mac-app-store` for a signed store package |
| `version` | Three numeric components, for example `0.1.0` |
| `upload` | Leave **false** to download the package for inspection. Use **true** only for an intentional App Store Connect upload. |

The build number is `github.run_number.github.run_attempt`, so rerunning an
upload gets a new build number. The workflow builds both Apple silicon and
Intel architectures, generates the Rust bindings before XcodeGen, and
validates the resulting universal executable.

For direct download it imports the Developer ID certificate into a
temporary keychain, signs with hardened runtime, waits for Apple
notarization, staples the accepted ticket to the app, and verifies it with
Gatekeeper. Download the `macos-developer-id-<run number>` artifact and
extract the distributable ZIP. That ZIP can be attached to a GitHub release;
this workflow does not create or publish a release.

For the store it verifies the provisioning profile's team, App ID, expiry,
and signing certificate, then signs the app and its installer package.
Download the `macos-app-store-<run number>` artifact. With `upload=false`,
no App Store Connect API credentials are required. With `upload=true`,
the workflow validates and uploads the package to App Store Connect.
Uploading a build does not submit App Review or publish the app.

Temporary keychains, certificate files, profiles, and API keys are cleaned
up when the build ends. The workflow also has an unconditional cleanup
step for failed or interrupted runs.

### Before the first App Store upload

Keep the **AppIcon** asset catalog and the copyright entry in
`macos/project.yml`. The workflow checks for both before uploading. Check the
app's privacy answers, age rating, pricing, and required macOS screenshots in
App Store Connect. [Apple's Mac screenshot sizes](https://developer.apple.com/help/app-store-connect/reference/app-information/screenshot-specifications/)

### Export compliance

HeatPlan uses `rustls` for HTTPS connections to thermopro-monitor servers.
In App Store Connect, choose **Standard encryption algorithms** because
the Mac binary includes this TLS implementation. Answer the France question
according to the countries planned for the release. For distribution in
France, Apple requires a French encryption declaration for this type of
encryption. [Apple's encryption documentation requirements](https://developer.apple.com/help/app-store-connect/reference/app-information/export-compliance-documentation-for-encryption/)

After Apple approves the documentation, find its code under
**App Information → App Encryption Documentation**. Set the
`MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE` variable in the `mac-app-store`
GitHub environment. The workflow adds both `ITSAppUsesNonExemptEncryption`
and `ITSEncryptionExportComplianceCode` before signing and checks the
values in the built app. Leave the variable unset to complete the
questionnaire in App Store Connect. [Apple's code instructions](https://developer.apple.com/documentation/bundleresources/information-property-list/itsencryptionexportcompliancecode)

## Mac App Store release checklist

1. Review the Mac build and check that its source matches the commit you plan
   to release from `main`. If you reuse a universal PR artifact for local
   packaging, verify that its Git tree is identical to the merged tree.
2. Run [macOS distribution](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/macos-distribution.yml)
   on `main` with `target=mac-app-store`, the version on the macOS draft, and
   `upload=false`. Download the signed `.pkg`. The workflow checks the app
   signature, the installer signature, and the permissions and quarantine
   attributes in the package. See [Pack a checked CI build locally](#pack-a-checked-ci-build-locally)
   if signing is available in your Mac's Keychain.
3. Open the `.pkg` in [Transporter](https://apps.apple.com/app/transporter/id1450874784)
   and choose **Deliver**. If the workflow already uploaded the build, wait
   for Apple to finish processing it. [Apple's upload guide](https://developer.apple.com/help/app-store-connect/manage-builds/upload-builds/)
4. Open [HeatPlan in App Store Connect](https://appstoreconnect.apple.com/apps/6845429620/distribution)
   and select the draft under **macOS**. Choose the processed build in
   **Build**, complete any required metadata and [export compliance](#export-compliance) questions,
   add the Mac screenshots, and fill in **App Review Information**. Use the
   existing shared **Full version** purchase on this app record.
   [Choose a build](https://developer.apple.com/help/app-store-connect/manage-builds/choose-a-build-to-submit)
5. Choose the release option, then click **Add for Review** and
   **Submit to App Review**. With manual release, click **Release This Version**
   after Apple approves the app.
   [Apple's App Review instructions](https://developer.apple.com/help/app-store-connect/manage-submissions-to-app-review/submit-an-app/)

### Pack a checked CI build locally

Use the universal `Release` app from the matching CI artifact. Keep its
original bundle ID and version. Have the matching Mac App Store Connect
profile and the Apple Distribution and Mac Installer Distribution identities
with their private keys in Keychain. Find the identity names with
`security find-identity -v`. The installer identity may be listed as
`3rd Party Mac Developer Installer`.

Run the following from the repository root in Bash. Set the five inputs
to your local paths and exact identity names. This packages a copy and
keeps the original build intact. If Apple has issued an export compliance
code, export `MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE` in your local shell
before running it.

```bash
set -euo pipefail
APP_INPUT=/absolute/path/to/unpacked/HeatPlan.app
APP_PROFILE=/absolute/path/to/HeatPlan.provisionprofile
APP_IDENTITY='Apple Distribution: Organization (TEAMID)'
INSTALLER_IDENTITY='3rd Party Mac Developer Installer: Organization (TEAMID)'
PACKAGE=/absolute/path/to/HeatPlan-Mac-App-Store.pkg

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/HeatPlan.app"
ditto "$APP_INPUT" "$app"
if [[ -n "${MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE:-}" ]]; then
  plutil -replace ITSAppUsesNonExemptEncryption -bool YES "$app/Contents/Info.plist"
  plutil -replace ITSEncryptionExportComplianceCode -string "$MAS_ENCRYPTION_EXPORT_COMPLIANCE_CODE" "$app/Contents/Info.plist"
fi
cp "$APP_PROFILE" "$app/Contents/embedded.provisionprofile"
security cms -D -i "$APP_PROFILE" -o "$work/profile.plist"
python3 - "$work/profile.plist" "$app/Contents/Info.plist" "$work/entitlements.plist" <<'PY'
import datetime
import plistlib
from pathlib import Path
import sys

profile_path, info_path, output = map(Path, sys.argv[1:])
profile = plistlib.loads(profile_path.read_bytes())
info = plistlib.loads(info_path.read_bytes())
grant = profile["Entitlements"]
bundle = info["CFBundleIdentifier"]
allowed_ids = {f"{prefix}.{bundle}" for prefix in profile["ApplicationIdentifierPrefix"]}
if grant["com.apple.application-identifier"] not in allowed_ids:
    raise SystemExit("The App Store profile does not match the app's bundle ID")
expires = profile["ExpirationDate"].replace(tzinfo=datetime.timezone.utc)
if expires <= datetime.datetime.now(datetime.timezone.utc):
    raise SystemExit("The App Store profile has expired")
if (
    not {"OSX", "macOS"}.intersection(profile["Platform"])
    or profile.get("ProvisionedDevices")
    or profile.get("ProvisionsAllDevices")
    or grant.get("get-task-allow")
    or grant.get("com.apple.security.get-task-allow")
):
    raise SystemExit("Use a Mac App Store distribution profile")
entitlements = plistlib.loads(Path("macos/ThermoProMonitor/ThermoProMonitor.entitlements").read_bytes())
for key in ("com.apple.application-identifier", "com.apple.developer.team-identifier"):
    entitlements[key] = grant[key]
output.write_bytes(plistlib.dumps(entitlements))
PY

chmod -R a+rX,go-w "$app"
xattr -rsd com.apple.quarantine "$app"
codesign --force --timestamp --options runtime --sign "$APP_IDENTITY" \
  --entitlements "$work/entitlements.plist" "$app"
codesign --verify --deep --strict --verbose=2 "$app"
xcrun lipo -archs "$app/Contents/MacOS/HeatPlan"

(umask 022; productbuild --sign "$INSTALLER_IDENTITY" --component "$app" /Applications "$PACKAGE")
pkgutil --check-signature "$PACKAGE"
python3 macos/scripts/check-app-store-package.py "$PACKAGE"
```

Confirm that `lipo` reports `arm64` and `x86_64`. If macOS asks for Keychain
access, allow the signing tool to use the installer key. Continue at the
Transporter step once the local checks pass.

### Tell App Review about the server mode

The app can read a thermopro-monitor server, under Settings, Advanced, and
it shows air conditioners only with a server that has them. A reviewer has
no such server and cannot find this alone, and the review guidelines ask
for hidden or unusual features to be described. So explain it in **App
Review Information, Notes** in App Store Connect, for example:

> The app works on its own: it listens to ThermoPro Bluetooth thermometers
> near the Mac and shows their readings. It needs no account and no server.
>
> The free version shows up to four thermometers. The purchase is in Settings,
> Full version. It opens more thermometers, the CSV file and reading a server.
>
> Optional, in the full version: people who run the open source thermopro-monitor server at home
> can read it instead. Open Settings, Advanced, choose Server, type the
> address and press Connect. The app checks the address before it keeps it.
> If the server controls air conditioners, the app shows them and their
> controls; otherwise it shows nothing about air conditioners.
>
> You can try this with our demo server with made-up readings: <address>.
> Source code: https://github.com/denisvmedia/thermopro-monitor

Give the address of a demo server with made-up data (`macos/scripts/demo/`
has a seed and fake devices), never of your own home: the reviewer sees
everything the server shows. Remove the last paragraph's address if you
run no demo server, and expect a question about it. The reviewer probably
has no thermometer either, so attach a short video of the app with real
readings.

### Diagnose failures

- **Missing or setup placeholder:** upload the named value using step 6.
  The error prints the secret name, never its value.
- **No valid signing identity:** ensure the exported `.p12` includes the
  private key, and that its password, certificate type, and team match.
- **Provisioning profile mismatch:** regenerate the Mac App Store Connect
  profile for this App ID and the same Apple Distribution certificate
  that is stored in `MAS_APP_CERT_P12`.
- **90255:** the final installer records files or directories as private
  to their owner. Normalize the copied app with `chmod -R a+rX,go-w "$app"`,
  sign it, rebuild the installer, and run `check-app-store-package.py` on
  the signed `.pkg` before delivering it again.
- **91109:** a file in the installer has the `com.apple.quarantine` extended
  attribute. Remove it from the copied release bundle with
  `xattr -rsd com.apple.quarantine "$app"` after embedding the provisioning
  profile. Re-sign the app, rebuild the installer, and run the same package
  check. [Apple's quarantine requirement](https://developer.apple.com/support/upcoming-requirements/requirement-20250218a)
- **Notarization rejected:** use the submission ID reported by the job to
  inspect the Apple notary log. No distributable artifact is produced
  until notarization and stapling both succeed.
- **Upload validation failed:** correct the reported app metadata or
  packaging problem, then deliver again. Apple allows the same build
  number when the prior upload failed.
  [Build upload statuses](https://developer.apple.com/help/app-store-connect/reference/app-uploads/build-upload-statuses/)

## Renewing

| What | Lasts | When it expires |
|---|---|---|
| Apple Distribution, Mac Installer Distribution | 1 year | create a new one (step 2) and update its two secrets |
| Mac App Store Connect profile | as long as its certificate | open it under [Profiles](https://developer.apple.com/account/resources/profiles/list) → Edit → pick the new certificate → Generate, then update `MAS_PROVISIONING_PROFILE` |
| Developer ID Application | check the certificate's actual expiry date in the Apple portal | create a new one and update its secrets before it expires |
| App Store Connect API key | until revoked | revoke it in App Store Connect if it leaks, then create a new one |

If a secret leaks, revoke it at Apple first (certificates under
[Certificates](https://developer.apple.com/account/resources/certificates/list),
keys in App Store Connect), then replace it in GitHub.
