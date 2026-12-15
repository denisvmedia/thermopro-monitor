# Release HeatPlan on Google Play

The [Android App Bundle workflow](../.github/workflows/android-distribution.yml)
builds the release variant for arm64-v8a and x86_64. It checks the package,
version, Android SDK levels, native library alignment, and APK packaging.
For phone and tablet submissions, Google Play currently requires Android 16
(API 36) and 16 KB page size support. Recheck both before submitting.
[Target SDK requirements](https://support.google.com/googleplay/android-developer/answer/11926878)
and [16 KB page size requirements](https://developer.android.com/guide/practices/page-sizes).

## Set up the Play upload key

Confirm `uk.vojt.denis.thermopro.monitor` as the Play package name. Set up
[Play App Signing](https://developer.android.com/studio/publish/app-signing)
with a dedicated upload key in a password-protected PKCS#12 keystore. Keep
a backup of the keystore and its password outside the repository. If Play
already has a registered upload key, use that key and certificate.

Use the GitHub `google-play` environment, which is restricted to `main`.
Add these values there. GitHub also supports optional required reviewers.
[GitHub environment settings](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments).

| Kind | Name | Value |
| --- | --- | --- |
| Secret | `PLAY_UPLOAD_KEYSTORE_BASE64` | One-line base64 of the PKCS#12 keystore |
| Secret | `PLAY_UPLOAD_KEYSTORE_PASSWORD` | Keystore password |
| Variable | `PLAY_UPLOAD_KEY_ALIAS` | Upload key alias inside the keystore |
| Variable | `PLAY_UPLOAD_CERT_SHA256` | SHA-256 of the Play upload certificate |

Use the SHA-256 under **Upload key certificate** in Play Console. For a first
release, export the public upload certificate with `keytool -exportcert`
and use that certificate to register the upload key. Its DER file is the
input to the SHA-256 command. The signing step checks the certificate
against the configured fingerprint before signing.

## Build and hand off a release

1. Run **Android App Bundle** from `main` with the user-facing `version_name`
   and a positive `version_code` greater than every code already uploaded to
   Play, including test tracks. Google Play limits
   [version codes](https://support.google.com/googleplay/android-developer/answer/17367361)
   to 2,100,000,000.
2. Select **Sign with the protected Google Play upload key**. If the
   environment requires review, approve the job. Download
   `heatplan-android-play-aab` once the signing job passes.
3. Upload the signed AAB manually to **Internal testing** in Play Console.
   Install from the tester link and verify Bluetooth permissions, live
   readings, history retention, and any server setup used in testing.
4. Run closed testing when Play Console requires it and obtain maintainer
   approval before promoting to production.

Use the [store listing draft](android-play-listing.md) for the Play Console
copy and declarations.

The workflow also produces an unsigned AAB for build verification. Pull
requests exercise the signing and APK generation steps with a disposable
certificate. The protected job produces the AAB to upload, and Play signs
the APKs it delivers to testers and customers.

The [sideloadable test APK](../android/README.md#install-a-test-apk) uses
the debug or dedicated sideload test certificate. Moving to a Play build with
the same package name requires uninstalling the sideloaded app first. Export the plan and recorded
readings before uninstalling to keep copies of local data.
