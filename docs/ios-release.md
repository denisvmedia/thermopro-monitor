# Releasing the iPhone and iPad app

The app has the bundle ID of the Mac app, `uk.vojt.denis.thermopro-monitor`,
so both share one record and one page in the App Store. The certificate and
the API key of the Mac app work here too. If they are not set up yet, follow
[macos-signing.md](macos-signing.md), steps 1, 2 (Apple Distribution) and 4.

## Try it on your own iPhone

A simulator has no Bluetooth, so reception can only be checked on a device.

1. Once per Mac: install Xcode, [rustup](https://rustup.rs) and XcodeGen
   (`brew install xcodegen`), and run `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`.
2. In the repository: `ios/scripts/rust.sh`, then `cd ios && xcodegen generate`
   and `open HeatPlan.xcodeproj`.
3. Connect the iPhone with a cable and tap **Trust** on it. On the iPhone
   turn on Settings, Privacy & Security, **Developer Mode**; it restarts.
4. In Xcode: the HeatPlan target, **Signing & Capabilities**, **Automatically
   manage signing**, and your team. Pick the iPhone at the top and press Run.

Such a build is the free version, and it can buy the full one only when the
purchase exists in App Store Connect.

XcodeGen writes the project anew, so the team has to be chosen again after
each `xcodegen generate`.

## Once: the profiles and the record

The app has widgets. They are a second program inside it, with an ID of its
own, and they share a folder with the app through an app group.

1. [Identifiers → App Groups → Add](https://developer.apple.com/account/resources/identifiers/add/applicationGroup):
   `group.uk.vojt.denis.thermopro-monitor`.
2. [Identifiers → Add](https://developer.apple.com/account/resources/identifiers/add/bundleId):
   an **App ID** for an app, explicit, `uk.vojt.denis.thermopro-monitor.widgets`.
   Turn on **App Groups** in it and choose the group with **Configure**. Do
   the same in the app's own ID, `uk.vojt.denis.thermopro-monitor`. If Apple
   then says that the profiles of the Mac app became invalid, open each one,
   press **Edit** and **Save**, and put the new file into its secret.
3. [Profiles → Add](https://developer.apple.com/account/resources/profiles/add):
   under **Distribution** choose **App Store Connect** (the one for iOS), the
   app's ID, and the same Apple Distribution certificate that is in
   `MAS_APP_CERT_P12`. Download the `.mobileprovision` file. Make a second
   one for the widgets' ID.
4. Put them into GitHub:

   ```sh
   base64 -i HeatPlan_iOS.mobileprovision | gh secret set IOS_PROVISIONING_PROFILE \
     -R denisvmedia/thermopro-monitor --env mac-app-store
   base64 -i HeatPlan_Widgets.mobileprovision | gh secret set IOS_WIDGETS_PROVISIONING_PROFILE \
     -R denisvmedia/thermopro-monitor --env mac-app-store
   ```

5. In [App Store Connect](https://appstoreconnect.apple.com/apps), open the
   app and add the platform **iOS** (Add Platform, at the left).

## Once: the purchase

The app is free, and one purchase opens the full version: more than four
thermometers, widgets, the CSV file and an own server. The Mac app has the
same limits and sells the same product, so whoever buys it on one device has
it on the others with the same Apple Account.

1. App Store Connect, **Business**: accept the agreement for paid apps and
   fill in the bank and tax forms. Without it the app gets no price.
2. The app, **In-App Purchases**, **+**: type **Non-Consumable**, product ID
   `uk.vojt.denis.thermopro_monitor.full`, with a name, a description and the
   price. Turn on Family Sharing if you want it: it cannot be turned off again.
3. The review asks for a picture of the purchase: take `phone-buy.png` from
   the `ios-screenshots` artifact. If it is not there, the test store of the
   build machine did not answer: run the UI test `testPurchase` on a Mac with
   Xcode 27.
4. Add the purchase to the first version that you submit. Apple reviews the
   first purchase only together with a version of the app.

In a simulator, `ios/HeatPlan.storekit` stands in for the App Store. Its
price is only for tests. In TestFlight a purchase costs nothing.

## Each release

1. [Actions → iOS distribution](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/ios-distribution.yml),
   **Run workflow** on main. Enter the version and a build number higher than
   the latest upload for that version in App Store Connect, including builds
   uploaded from Xcode. With `upload` off, the signed `.ipa` is only an artifact
   of the run. With it on, the build goes to App Store Connect.
2. After some minutes the build is in **TestFlight**. Install it on a small
   iPhone, a large iPhone and an iPad, next to real thermometers, and go
   through the list below. For internal testing on iPhone or iPad, first
   accept the invitation from Apple in TestFlight. If HeatPlan is already
   listed, use **Update** and check the build number before testing the purchase.
3. Choose the build in the version's page and submit it for review.

What to check on a device:

- the first start: Bluetooth is asked for after **Continue**, and the
  thermometers appear by themselves;
- Bluetooth turned off and on again, and refused in the Settings app;
- the app in the background for a while, then opened: the readings go on, and
  a TP357S or TP358S fills the empty span within a minute or two;
- out of range of all thermometers;
- the purchase, and **Restore purchase** after the app was deleted and
  installed again;
- the widgets on the home screen and the lock screen: they have the time of
  the last reading, and a tap opens the app;
- the charts and the plan editor with fingers;
- a plan sent from the Mac with AirDrop or Files and opened in the settings.

## The texts for the store

**Name:** HeatPlan for ThermoPro (see the note about names in
[macos-signing.md](macos-signing.md#5-create-the-app-in-app-store-connect-store-only)).

**Subtitle:** Your home as a heat map

**Description:**

> HeatPlan shows the temperature and humidity of your home on its own floor
> plan, room by room, as a heat map.
>
> It listens to ThermoPro Bluetooth thermometers near your iPhone or iPad.
> There is nothing to pair, no account and no cloud: the readings, the plan
> and the history stay on your device.
>
> - Draw your home with your fingers, or trace a photo of a floor plan.
> - See at once where it is warm, cold, damp or dry.
> - Go back in time on the plan, and look closer in the charts.
> - Dew point, water in the air and battery level for every thermometer.
> - Degrees Celsius or Fahrenheit.
> - Widgets for the home screen and the lock screen (full version).
> - The whole history as a CSV file (full version).
> - Send your plan between your Mac, iPhone and iPad as a file.
>
> The free version shows up to four thermometers. One purchase, with no
> subscription, opens the full version on your iPhone, iPad and Mac: as many
> thermometers as you have, widgets, the CSV file, and your own
> thermopro-monitor server.
>
> Works with ThermoPro TP357, TP357S, TP358, TP358S, TP359, TP393 and similar.
>
> Good to know: an iPhone or iPad hears the thermometers only while the app is
> open and they are in range. When you reopen HeatPlan, it can recover missed
> readings from a thermometer's memory. We've tested this with the TP358S,
> which stores up to 20 days of history. The TP357S is expected to work too
> (best-effort support). HeatPlan sets the thermometer's clock before reading
> its history. With other models, gaps remain in the history. For continuous
> recording, use HeatPlan on a Mac that stays on or the free open-source server.
>
> HeatPlan is an independent app. It is not made or endorsed by ThermoPro,
> which is a trademark of its owner. Do not rely on the readings for health,
> food or safety.

**Keywords:** temperature,humidity,thermometer,hygrometer,floor plan,heat map,dew point,climate,room,bluetooth

**Category:** Utilities. **Age rating:** none of the listed content.

**Privacy policy:** `https://github.com/denisvmedia/thermopro-monitor/blob/main/docs/privacy.md`.
**App privacy:** Data Not Collected. Check this answer again before the first
release with the weather: the app sends the rounded coordinates of home to a
weather service that the person adds, after a notice, and never to the
developer. See [privacy.md](privacy.md#if-you-add-a-weather-service).

**Support URL:** `https://github.com/denisvmedia/thermopro-monitor/issues`

**Pictures:** label a pull request `ci-screenshots` and take them from the
`ios-screenshots` artifact. They have the sizes the store asks for and show
the made-up example home.

## Notes for App Review

> The app listens to ThermoPro Bluetooth thermometers near the device, and
> connects to some models to read their stored history. You
> probably have none, so the app has an example home with made-up readings:
> on the first screen tap "Look at an example". Later it is in Settings,
> Advanced, "Look at an example home". Every screen works there except the
> plan editor, which you reach with "Draw your floor plan" on the first
> screen or the pencil button without the example.
>
> The purchase is in Settings, Full version. It opens more than four
> thermometers, widgets, the CSV file and an own server.
>
> No account is needed. Optional, for people who run the open source
> thermopro-monitor server at home: Settings, Advanced, Server. The app checks
> the address before it keeps it. If that server controls air conditioners,
> the app shows them too.
>
> Source code: https://github.com/denisvmedia/thermopro-monitor

Attach a short video of the app next to a real thermometer.
