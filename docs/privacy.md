# Privacy

This is the privacy policy of HeatPlan for Mac, iPhone, iPad, and Android.

**The developer receives no data from HeatPlan.** HeatPlan has no developer
account, ads, analytics, or tracking. If you connect to a server, its operator
handles the data exchanged with that server. If you add a weather service, that
service gets the place of your home.

## If you add a weather service

The weather is off until you enter the address of a weather service in Settings
or in the config file of your server. HeatPlan has no service of its own and
suggests none.

HeatPlan then sends that service the coordinates you entered, rounded to two
decimals, which is about 1 km. It does not ask your device where you are. As
with every request on the internet, the service also sees the IP address of the
device or the server that asks, and the name and the version of the app. It
gets no readings and nothing else about your home. HeatPlan asks only while you
look at the plan.

You choose the service, and its own terms and privacy policy apply to what it
gets. The address and the coordinates stay in the settings of the app or in the
config file of the server. **Turn off** in Settings deletes them from the app.

## On Mac, iPhone, and iPad

- **Bluetooth.** The app listens to what ThermoPro thermometers near the
  device broadcast: temperature, humidity and battery level. To fill holes in
  the history it connects to models that remember their readings. Clock
  updates are off by default. You can enable automatic updates in Settings
  or set the selected thermometer's clock from its chart. If you choose a
  Temtop air monitor in Settings, the app also connects to it to read CO₂,
  temperature, humidity and battery level, now and as the monitor stored them. The app does not
  use Bluetooth to find out where you are.
- **The history, the floor plan and the names** you give to rooms and
  thermometers stay on your device, in the app's own storage. They can be
  part of a backup of the device that you make with Apple's services.
- **A picture** you choose or photograph to draw your floor plan over stays
  on your device. The app uses the camera and your photos only when you ask
  for such a picture, and sees only that one.

### If you use an Apple device with a server

In the advanced settings you can point the app to a
[thermopro-monitor](https://github.com/denisvmedia/thermopro-monitor) server
that you or someone you know runs. The app then exchanges readings and air
conditioner commands with that server, and keeps the cookies of its sign-in
page if it has one. Whoever runs the server is responsible for the data on
it. The widgets ask the server too. Without a server and a weather service the
app itself makes no network connections, except to the App Store for the
purchase.

### If you buy the Apple full version

Apple handles the purchase on the Mac, iPhone and iPad. The app asks the App Store
only whether the full version was bought, and keeps the answer on your device.
The developer does not learn who bought it.

### Deleting data on Apple devices

**Reset everything…** in the settings, under Advanced, deletes the plan, the
names, the settings and the sign-in, and the recorded history too if you ask
for it. Deleting the app from an iPhone or iPad deletes all of it.

## On Android

- **Bluetooth.** HeatPlan reads compatible thermometers' broadcasts to record
  their identity, temperature, humidity, battery level, and signal strength.
  Android 11 and older require location permission for Bluetooth discovery.
  HeatPlan uses that permission to discover thermometers and does not request
  geographic coordinates. On Android 13 and later, background collection is
  optional and uses an ongoing notification you can stop.
- **Local storage.** Readings, room and thermometer names, floor plans, and
  imported tracing pictures are kept in the app's private storage. HeatPlan
  reads a plan or picture you choose through Android's file picker. Exports
  are written to the destination you choose, which may be another app or
  a cloud storage provider.
- **Server mode.** If you choose a server, HeatPlan requests readings, history,
  and the plan from it. If that server supports air conditioner control, HeatPlan
  sends the commands you choose. Connections use HTTPS or explicitly enabled
  unencrypted HTTP for local addresses. Optional air conditioner sign-in
  takes place on the server's HTTPS login page. HeatPlan encrypts the saved
  session cookie with Android Keystore and uses it with the configured server.
  The server operator controls its own sign-in and data retention.
- **Deleting data.** **Reset HeatPlan** in Settings removes the local floor
  plan, tracing image, preferences, and saved server sign-ins. Select
  **Also delete local history** to remove recorded readings. Uninstalling
  clears HeatPlan's private storage. Manage exported files at their destinations
  and server data with the server operator.

## Questions

Ask in the [issues](https://github.com/denisvmedia/thermopro-monitor/issues).
Please do not post your floor plan there. If this policy changes, the history
of this file shows how.
