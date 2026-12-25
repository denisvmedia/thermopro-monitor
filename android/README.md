# HeatPlan for Android

HeatPlan is a native Compose app for ThermoPro Bluetooth thermometers. It uses
the same Rust scene, Bluetooth frame parser, SQLite history, and server
protocol as the other HeatPlan apps. The first release is a sideloadable test
APK. It does not need a Google Play account.

The code in this directory is distributed under the
[PolyForm Strict License 1.0.0](LICENSE) (`PolyForm-Strict-1.0.0`). The
license text is bundled with HeatPlan and available under **Settings →
About and licenses**.

## Install a test APK

1. Open a successful [Android APK workflow run](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/android.yml).
2. Download its `heatplan-android-<run number>` artifact and extract the APK.
   The filename includes the version and build number.
3. On a phone or tablet, open the APK and allow installation from the app that
   opened the file when Android asks. With an already authorized USB debugging
   setup, run `adb install -r HeatPlan-0.1.0-<build>-debug.apk` instead.
4. Open HeatPlan and choose Bluetooth, your own server, or the example home.

The APK supports Android 8.0 and up on arm64 devices and x86_64 emulators.
The build checks both ABIs and 16 KB compatibility for every bundled native
library. Other ABIs are outside the initial device matrix.

Regular CI artifacts use the runner's debug key. For repeated sideloading,
use the **test-signed APKs** from the workflow on `main`. Android can update
an installed test APK in place when the next build uses the same signing key
and a higher version code. The emulator upgrade check verifies that settings,
a floor plan, and recorded SQLite history survive that replacement.
[Android app signing](https://developer.android.com/studio/publish/app-signing)

If switching from a runner-signed debug APK to the test key, export the plan
and history before uninstalling. Uninstalling clears private app data. For
locally built debug APKs, keep using the same Android debug keystore.

## Sign APKs for repeated sideload testing

Create a dedicated PKCS#12 test keystore and retain a backup of it and its
password outside the repository. Use a separate signing key for Google Play.
In GitHub, restrict the `android-test-apk` environment to the `main` branch
and add these values there.
[GitHub environment settings](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)

| Kind | Name | Value |
| --- | --- | --- |
| Secret | `TEST_APK_KEYSTORE_BASE64` | One-line base64 of the test keystore |
| Secret | `TEST_APK_KEYSTORE_PASSWORD` | Password for the PKCS#12 store and key |
| Variable | `TEST_APK_KEY_ALIAS` | Alias inside the test keystore |
| Variable | `TEST_APK_CERT_SHA256` | SHA-256 fingerprint of the test certificate |

Use **Android APK** → **Run workflow** from `main` and select **Sign with the
protected sideload test key from main**. Download the
`heatplan-android-test-<run number>` artifact. Install its
`HeatPlan-0.1.0-<build>-test.apk` the same way as the regular APK. Keep using
test-signed builds for updates. The signing job verifies the configured
certificate and 16 KB alignment after signing.

For Google Play builds, see [Release HeatPlan on Google Play](../docs/android-release.md).

## Build locally

Install JDK 17, Rust, Python 3, and the Android SDK command-line tools. On a
Linux host, also install D-Bus development headers and `pkg-config` for the
host UniFFI generator. With the SDK installed, enter the repository and run:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
sdkmanager "platforms;android-36" "build-tools;36.0.0" "ndk;30.0.16248370"
cd android
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
```

Set `ANDROID_HOME` to the SDK path or set `sdk.dir` in
`android/local.properties`. The output is `app/build/outputs/apk/debug/app-debug.apk`.
Gradle builds Rust for the APK's two ABIs and regenerates the Kotlin bindings
from the same library. Host builds and tests still use the existing Cargo
entry points. The pinned NDK supports [16 KB devices](https://developer.android.com/guide/practices/page-sizes).
Android 16 is the current [Google Play target for new phone and tablet apps](https://support.google.com/googleplay/android-developer/answer/11926878).

Run `./gradlew :app:connectedDebugAndroidTest` with an Android device or
emulator connected. The example home provides a network-free, radio-free
scene for UI checks. The Android workflow also covers the Location permission
dialog on Android 11 and Nearby devices on Android 16, including an app
relaunch after real permission revocation. The Android 16 emulator uses a
virtual thermometer to check that readings resume after Bluetooth is
turned back on. Validate physical thermometers and OEM behavior on a phone.
[Android Emulator networking](https://developer.android.com/studio/run/emulator-networking)

## Comfort and tips

Tap the face on a room to see its temperature, humidity and CO₂, and
[what to do](../docs/comfort.md) about them. The bulb above the plan collects
the tips of all rooms. Tips need current readings, so the faces and the bulb are
hidden while the server is unavailable.

Add a [weather service](../docs/weather.md) in Settings to see how it is outside
and what to wear: tap the **Outside** tile.

## Explore history

Select a thermometer to open its history. Choose a preset or **Choose dates…**
for whole days in local time. Tap the chart to see temperature, relative
humidity, and water in air at the same time. Pinch to zoom and drag sideways to
move through time. **Open chart** gives the plot more space and preserves the
position and cursor when you close it.

With TalkBack, focus the chart and open its actions menu to read the latest,
previous, or next available sample. Use **Show earlier times** or **Show later
times** to move the visible period.

The **Inside average** timeline controls the readings shown on the floor plan.
Choose its period, then tap the line or move the slider to select a time.
**Play** replays the period and **Now** returns the plan to live readings.

## Bring your floor plan

In Settings, choose **Import plan** and select an existing HeatPlan JSON floor plan.
The shared Rust parser validates the file before Bluetooth mode opens it.
**Export plan** saves your local plan through Android's document picker.

On a phone, the selected thermometer's readings and history are below the
floor plan. Tap a room or sensor on the plan, or choose **Thermometers** to
open the sensor list. Wide tablets can show the sensor list, plan, and readings
side by side. With TalkBack, the **Floor plan** actions include zoom, movement,
and fitting the whole plan on screen.

Choose **Edit plan** next to the map layers on a local or example dashboard. Use **Draw room** or
**Draw walls**, tap the corners in order, and finish the shape. **Select** lets
you drag rooms, corners, and thermometer pins. Use **Snap** to align new and
moved points, and **Undo** or **Redo** to revisit geometry and thermometer
changes. The thermometer list also lets you edit names, place an unmounted
thermometer, and ignore unwanted readings.

**Choose image** adds a trace reference through the document picker. Choose
**Save** to keep changes to the reference, or **Discard** to keep the previous
image. The local reference stays in private app storage and is separate from
the shared layout JSON. **Apply** keeps edits for the current example session. To edit a
server-owned plan, use its web layout editor.

## Export or reset local data

In Settings, **Export local history as CSV** saves recorded readings from this
device using the current Celsius or Fahrenheit setting. Readings stored on a
server can be managed on that server.

**Reset HeatPlan** returns to the welcome screen and clears the local floor
plan, trace image, preferences, and saved server sign-ins. Recorded readings
and their sensor names stay unless you select **Also delete local history**
before confirming. A reset also stops background collection. Export any files
you want to keep before deleting their local copies.

## Air conditioners on a server

If the connected server exposes air conditioners, tap a unit’s marker on the
floor plan or choose it below the plan. The dialog shows the current state,
the target temperature, and the modes and fan speeds the unit reports. A
pending change stays visible while the server waits for confirmation from the
unit.

Servers can allow changes, require sign-in, or offer viewing only. Sign-in
opens the server’s proxy page over HTTPS. HeatPlan checks the session at the
configured server and encrypts the saved session on the Android device.
**Sign out of HeatPlan** clears the app’s session for that server. A proxy
that requires an external browser or a passkey association for its sign-in
page may require using the server’s dashboard in a browser. Local HTTP
servers still support viewing and open controls when explicitly enabled.

## Data sources and permissions

- **Bluetooth** uses passive advertisements. No pairing or GATT connections
  are needed. The Rust core decodes supported ThermoPro packets and keeps
  measurements in private SQLite storage. Android 12 and later use Nearby
  devices permission. Older Android versions need Location permission and
  Location enabled for discovery. HeatPlan does not use readings to determine
  your physical location. [Android Bluetooth permissions](https://developer.android.com/develop/connectivity/bluetooth/bt-permissions)
- **Server** accepts the address of an existing thermopro-monitor instance.
  Use HTTPS, or explicitly allow HTTP for a private LAN address. The Rust
  HTTPS client uses the Android trust manager. The server owns its history
  and floor plan.
- **Example home** generates sample readings in memory and works without
  permissions. It can be opened from Settings.

### Bluetooth when the app is in the background

On Android 13 and later, open the Bluetooth dashboard and turn on
**Collect in background** in Settings. HeatPlan needs permission to show a
notification with a **Stop collection** action. It uses one scanner for the
dashboard and the foreground service. The background scan filters for
manufacturer-data advertisements so collection can continue with the screen
off. The Rust decoder still verifies the thermometer frame.

You can stop from Settings or the notification. Switching to a server or the
example home ends the local collection session. The session is opt-in each
time. If Android stops the app, open it and start collection again. Restricted
battery settings, Doze, radio availability, and vendor policies can interrupt
collection. On Android 8–12, keep the dashboard open for Bluetooth readings.
Use an always-on server when you need continuous history.

The signed APK 87 stored new simulated readings with the screen off on
Android 13 and 16. After forced Doze, collection resumed on wake while the
dashboard was still closed. During one minute of screen-off collection the
app used 510–760 ms of CPU time across the emulator runs. Actual battery use
and recovery on physical phones depend on the device's power management.
[Android 13 and 16 test runs](https://github.com/denisvmedia/thermopro-monitor/actions/runs/49595956563) ·
[ARM64 results](https://github.com/denisvmedia/thermopro-monitor/issues/54#verification-of-the-merged-android-implementation)

[Bluetooth background behavior](https://developer.android.com/develop/connectivity/bluetooth/ble/background) ·
[Foreground service controls](https://developer.android.com/develop/background-work/services/fgs/handle-user-stopping)

### Test with a physical Android phone

Install a [test-signed APK](#sign-apks-for-repeated-sideload-testing). Keep a
known supported thermometer near the phone for the duration of the test.

1. Select **Use this device’s Bluetooth**, grant the requested permission,
   and confirm the thermometer's last-seen time updates. Open its chart and
   rotate the phone. Once the chart has several minutes of readings, use
   **Force stop** in Android's app info screen, reopen HeatPlan, and confirm
   the readings are still there. If you have a server, connect to it from
   Settings and confirm its plan and history load, then switch back to
   Bluetooth.
2. On Android 13 or later, enable **Collect in background** and allow
   notifications. Confirm the collection notification appears. Go to the home
   screen and lock the phone for 15 minutes. Unlock it, wait two minutes on
   the home screen, then open HeatPlan. Export the local history as CSV and
   check for samples during the locked interval and after wake, before you
   opened the app. Use **Stop collection** in the notification and check that
   the notification goes away.
3. To measure overnight gaps and battery use, repeat the locked-screen test
   with the phone stationary and unplugged. Use the same location and power
   settings for a second night with collection off. Compare the CSV timestamps
   against the locked interval. Record the start and end battery levels and
   check HeatPlan's entry in Android's battery usage screen.

Report the APK build, phone model, Android version, thermometer model, power
settings, sample gaps, and battery use. A short CSV excerpt with sensor names
removed is enough to show a gap.

Home data stays local or comes from the server you select. HeatPlan is an
independent app. ThermoPro is a trademark of its owner.
