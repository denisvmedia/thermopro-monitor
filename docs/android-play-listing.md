# HeatPlan Google Play listing draft

## English listing

**App name**

HeatPlan for ThermoPro

**Short description**

See temperature, humidity, and history on your home's floor plan

**Full description**

See which rooms are warm, cool, dry, or humid. HeatPlan shows readings from
compatible ThermoPro Bluetooth thermometers on a floor plan you can draw
yourself.

- Switch between temperature and humidity heat maps.
- Select a thermometer to see its battery level, signal strength, dew point,
  and history. Zoom into the charts or replay a period on the floor plan.
- Draw rooms, place your sensors, or trace an image of your floor plan.
- Keep readings on your Android device and export the history as a CSV.
- On Android 13 and later, turn on background collection with a notification
  you can use to stop it.
- If you run a thermopro-monitor server, connect to its plan and history.
  Control air conditioners when your server provides that feature.

Explore the example home before setting up thermometers. Live Bluetooth
measurements require a compatible ThermoPro thermometer.

HeatPlan is an independent app. ThermoPro is a trademark of its owner.

## Graphics and reviews

Use the 1080 × 1920 phone screenshots and 3200 × 1800 tablet screenshots in
this order. All readings are from the example home.

| Device | Screenshot | Suggested alt text |
| --- | --- | --- |
| Phone | [Floor plan](android-play-assets/phone-plan.png) | Temperature heat map and thermometer markers on the example floor plan. |
| Phone | [Kitchen history](android-play-assets/phone-history.png) | Kitchen temperature and humidity history with battery and signal readings. |
| Tablet | [Temperature plan](android-play-assets/tablet-plan.png) | Temperature heat map beside the thermometer list and kitchen history. |
| Tablet | [Humidity plan](android-play-assets/tablet-humidity.png) | Humidity heat map beside the thermometer list and bedroom history. |
| Tablet | [Expanded history](android-play-assets/tablet-history.png) | Full-screen temperature, humidity, and water-in-air chart for the kitchen. |
| Tablet | [Plan editor](android-play-assets/tablet-editor.png) | Floor-plan editor with room drawing, snapping, undo, and redo controls. |

The [Android APK workflow](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/android.yml)
captures the native screenshots. The phone images are cropped from
`phone-temperature-portrait.png` and `phone-history-portrait.png` in
`heatplan-android-screenshots-phone`. The four tablet views are in
`heatplan-google-play-tablet`.

The [512 × 512 icon](android-play-assets/icon.png) and
[1024 × 500 feature graphic](android-play-assets/feature-graphic.png)
are formatted for the store.
[Google Play preview asset requirements](https://support.google.com/googleplay/android-developer/answer/9866151).

App access can be demonstrated with **Explore the example home**. Real
Bluetooth and background collection require a thermometer. A user's own
server can provide optional air conditioner controls and its own sign-in.

For content rating, describe a home monitoring utility with an example
home, local floor plan and image editing, and access to a user's configured
server. It has no public user feed, ads, or in-app purchases. The Play
questionnaire determines the final rating.
[Content rating requirements](https://support.google.com/googleplay/android-developer/answer/9859655).

## Privacy and Data safety review

Use the [HeatPlan privacy policy](privacy.md) as the public policy at
`https://github.com/denisvmedia/thermopro-monitor/blob/main/docs/privacy.md`
once the Android text is on `main`. In the app, the **Privacy policy**
link is under **Settings** → **About and licenses**.
[Google Play User Data policy](https://support.google.com/googleplay/android-developer/answer/10144311).

The app's data paths inform the Play Console answers.

| App behavior | Details for the form |
| --- | --- |
| Local Bluetooth and storage | Thermometer identity, readings, battery level, and signal go to private SQLite. Floor plans, room and sensor names, and imported tracing images stay in app storage. The manifest opts out of Android cloud backup. |
| Export | The user chooses where to save a JSON plan or CSV history using the system file picker. A chosen document provider may synchronize that copy. |
| Optional server | The app reads from a user-configured server and sends requested air conditioner settings. A server requiring sign-in receives its session cookie over HTTPS. The server may retain access logs or account data under its own policy. |
| Optional weather service | Off by default. The user enters the address of a weather service and the coordinates of home, and confirms a notice before the app sends anything. The app then sends that service the coordinates rounded to two decimals (about 1 km) and no other data. It does not read the location of the device. |
| Network security | HTTPS is the normal server transport. The user can explicitly allow unencrypted local HTTP. |
| Developer services | HeatPlan has no developer-managed account, analytics, ad SDK, or hosted readings service. Server accounts are managed by the operator of that server. |
| Data deletion | Reset HeatPlan clears the plan, tracing image, preferences, and saved server sessions. The confirmation can also remove the local database. Data saved on a server or with an export provider is managed there. |

Review the off-device categories for the optional server, sign-in and weather
paths before submitting Data safety. The coordinates for the weather are an
approximate location. Google Play distinguishes local processing,
off-device collection, and transfers the user expressly initiates. An app
available exclusively through internal testing can defer this form.
[Data safety definitions and track requirements](https://support.google.com/googleplay/android-developer/answer/10787469).

## Permission declarations

| Permission | User-facing purpose |
| --- | --- |
| Nearby devices | Read broadcasts from nearby compatible thermometers. |
| Location on Android 8–11 | Satisfy the system permission for Bluetooth discovery. The app does not request geographic coordinates. |
| Notifications on Android 13 and later | Show the status and stop action for an explicitly started collection session. |
| `FOREGROUND_SERVICE_CONNECTED_DEVICE` | Continue receiving Bluetooth thermometer broadcasts when the user leaves the screen after turning on background collection. The session stops when the user turns it off or presses the notification action. |
| Internet | Connect to a server the user configures, including its optional HTTPS sign-in page, and to a weather service the user adds. |

For the connected-device declaration, record the actual flow on a phone
with a compatible thermometer. Show a live reading, opening Settings,
turning on background collection, leaving the app, and stopping collection
from the notification. HeatPlan reads broadcasts, so the video should show
the app's Bluetooth discovery and sensor readings.
[Foreground service declaration guidance](https://support.google.com/googleplay/android-developer/answer/13392821).

## Testing tracks

Check developer identity and registration for `uk.vojt.denis.thermopro.monitor`
under Android developer verification in Play Console. New personal accounts
also verify access to a physical Android device through the Play Console app.
[Play package registration](https://support.google.com/googleplay/android-developer/answer/16984799)
and [device verification](https://support.google.com/googleplay/android-developer/answer/14316361).

Start with internal testing and verify a Play-installed build on a phone
with real ThermoPro sensors. If Play Console identifies the developer account
as a new personal account subject to closed testing, obtain at least 12
testers opted in continuously for 14 days and apply for production access.
Check the account's current settings before making a production plan.
[Testing requirements for personal developer accounts](https://support.google.com/googleplay/android-developer/answer/14151465).
