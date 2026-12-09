# Signing the macOS app

The macOS app can be built and run on your own Mac without any of this:
a local build is signed ad hoc, and macOS runs it after you allow it once.
This guide is for the two ways of giving the app to other people:

- **Mac App Store**: the app is signed for the store and uploaded to App
  Store Connect.
- **Direct download**: the app is signed with Developer ID, notarized by
  Apple, and attached to a GitHub release.

Both need a paid Apple Developer account. Everything below is done once,
and then again only when a certificate or key expires (see
[Renewing](#renewing)).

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
| Repository | `APPLE_CERTIFICATE_BASE64` | Developer ID Application certificate, `.p12`, Base64 |
| | `APPLE_CERTIFICATE_PASSWORD` | the password of that `.p12` |
| | `APPLE_SIGNING_IDENTITY` | the certificate's name: `Developer ID Application: <name> (<Team ID>)` |
| | `APPLE_TEAM_ID` | your Team ID |
| | `APPLE_API_KEY` | App Store Connect API key, `.p8` text as it is (the same key can serve both) |
| | `APPLE_API_KEY_ID` | its ID |
| | `APPLE_API_ISSUER_ID` | the issuer ID |

The `mac-app-store` environment lets only workflows on `main` read its
secrets, so a pull request cannot reach them. All secrets start with a
placeholder, `PLACEHOLDER_REPLACE_WITH_<name>`, so a workflow can tell
"not filled in yet" from "wrong".

Your Team ID is shown at the top right of the developer site, after the
company name, and under
[Membership details](https://developer.apple.com/account#MembershipDetailsCard).

## 1. Register the App ID

[Identifiers → Add](https://developer.apple.com/account/resources/identifiers/add/bundleId)

1. Choose **App IDs**, then type **App**.
2. Platform: **macOS**. Bundle ID: **Explicit**,
   `uk.vojt.denis.thermopro-monitor`. Description: anything, such as
   "ThermoPro Monitor".
3. Leave the capabilities alone. The sandbox and Bluetooth access are
   entitlements in the app itself, not capabilities here.
4. Register.

The bundle ID cannot change after the first upload to the store.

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
2. App ID: `uk.vojt.denis.thermopro-monitor`. If it is missing from the
   list, the App ID was not registered for macOS: go back to step 1.
3. Certificate: the **Apple Distribution** certificate from step 2. It
   has to be the same one that goes into `MAS_APP_CERT_P12`.
4. Name it, such as "ThermoPro Monitor Mac App Store", then Generate and
   Download. You get a `.provisionprofile` file.

Direct download needs no profile: the Developer ID certificate is enough.

## 4. Create the App Store Connect API key

[App Store Connect → Users and Access → Integrations → App Store Connect API](https://appstoreconnect.apple.com/access/integrations/api)

1. Under **Team Keys**, add a key. Name: anything. Access: **App
   Manager**.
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
record. The provisioning profile does not.

The App Store rejects names that use another company's trademark
(guideline 5.2.1). "ThermoPro" is the sensor maker's brand, so the store
name may need to be a neutral one, such as "Room Climate". The
description can still say that the app works with ThermoPro sensors.

## 6. Put everything into GitHub

Run these on your Mac with the files at hand. The values come from files
or from a prompt, so they do not end up in your shell history.

```sh
R=denisvmedia/thermopro-monitor

# Mac App Store: environment mac-app-store
base64 -i AppleDistribution.p12        | gh secret set MAS_APP_CERT_P12         -R $R --env mac-app-store
gh secret set MAS_APP_CERT_PASSWORD                                            -R $R --env mac-app-store
base64 -i MacInstallerDistribution.p12 | gh secret set MAS_INSTALLER_CERT_P12   -R $R --env mac-app-store
gh secret set MAS_INSTALLER_CERT_PASSWORD                                      -R $R --env mac-app-store
base64 -i ThermoPro_Monitor_Mac_App_Store.provisionprofile \
                                       | gh secret set MAS_PROVISIONING_PROFILE -R $R --env mac-app-store
gh secret set ASC_API_KEY       -R $R --env mac-app-store < AuthKey_XXXXXXXXXX.p8
gh secret set ASC_API_KEY_ID    -R $R --env mac-app-store
gh secret set ASC_API_ISSUER_ID -R $R --env mac-app-store
gh variable set MAS_TEAM_ID     -R $R --env mac-app-store --body XXXXXXXXXX

# Direct download: repository secrets
base64 -i DeveloperIDApplication.p12 | gh secret set APPLE_CERTIFICATE_BASE64 -R $R
gh secret set APPLE_CERTIFICATE_PASSWORD -R $R
gh secret set APPLE_SIGNING_IDENTITY     -R $R   # Developer ID Application: <name> (<Team ID>)
gh secret set APPLE_TEAM_ID              -R $R
gh secret set APPLE_API_KEY              -R $R < AuthKey_XXXXXXXXXX.p8
gh secret set APPLE_API_KEY_ID           -R $R
gh secret set APPLE_API_ISSUER_ID        -R $R
```

To see the exact name for `APPLE_SIGNING_IDENTITY`:

```sh
security find-identity -v -p codesigning | grep "Developer ID Application"
```

To check what is set (names and dates only; GitHub never shows values):

```sh
gh secret list -R $R --env mac-app-store
gh variable list -R $R --env mac-app-store
gh secret list -R $R
```

## Renewing

| What | Lasts | When it expires |
|---|---|---|
| Apple Distribution, Mac Installer Distribution | 1 year | create a new one (step 2) and update its two secrets |
| Mac App Store Connect profile | as long as its certificate | open it under [Profiles](https://developer.apple.com/account/resources/profiles/list) → Edit → pick the new certificate → Generate, then update `MAS_PROVISIONING_PROFILE` |
| Developer ID Application | 5 years | create a new one and update its secrets. Apps signed earlier keep working. |
| App Store Connect API key | until revoked | revoke it in App Store Connect if it leaks, then create a new one |

If a secret leaks, revoke it at Apple first (certificates under
[Certificates](https://developer.apple.com/account/resources/certificates/list),
keys in App Store Connect), then replace it in GitHub.
