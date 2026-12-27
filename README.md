<div align="center">

# thermopro-monitor

**Your ThermoPro thermometers on a live floor plan of your home, with their whole history.**

[![CI](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS-informational)](#how-it-works)
[![Container](https://img.shields.io/badge/container-ghcr.io-blue)](https://github.com/denisvmedia/thermopro-monitor/pkgs/container/thermopro-monitor)
[![License: MIT, apps PolyForm Strict](https://img.shields.io/badge/license-MIT%2C%20apps%20PolyForm%20Strict-blue)](#license)

<img src="docs/readme/hero.gif" width="880" alt="The page replays a made-up day in an example flat, first as temperature and then as humidity. The sun warms the living room at noon, the air conditioner heats it in the evening and dries the air, dinner makes the kitchen warm and damp, and the bedroom window is open for half an hour before sleep. The room panel on the right follows the time slider.">

</div>

thermopro-monitor reads ThermoPro Bluetooth thermometers (TP357, TP358,
TP359, TP393 and similar), keeps every reading, and shows them on a floor
plan of your home. The thermometers send their readings in Bluetooth
advertisements, so there is nothing to pair. The apps for the Mac, iPhone and
iPad can also recover stored readings from supported models. See
[Missed time](#missed-time).

- **A heat map of your rooms**, by temperature or humidity, with a 24-hour
  slider to replay the day.
- **A panel per room**: the reading, its trend, dew point, battery, signal,
  and charts back to the first reading. The chart also shows how much water
  the air holds (absolute humidity), so you can tell air that only warmed up
  from air that got more water: from cooking, a shower, or people.
- **Comfort at a glance**: a face on every room, and tips that take the outside
  air into account: open a window, use a humidifier, turn the heating down. See
  [docs/comfort.md](docs/comfort.md).
- **The weather outside and what to wear**, with a weather service that you
  choose. Off by default, and it works without a thermometer too. See
  [docs/weather.md](docs/weather.md).
- **CO₂** from a Temtop C1+ air monitor, in the summary, in the room's panel
  and as a chart of its own. See [Air monitors](#air-monitors).
- **History kept forever** in SQLite, PostgreSQL or DuckDB (a build option).
- **Air conditioners** on the same map, with their controls, through a small
  companion service. Control can be open, or limited to signed-in users.
- **One binary** with the page built in. Works on a phone.

| On a phone | Humidity | Edit layout |
|---|---|---|
| <img src="docs/screenshots/phone.png" alt="The page on a phone, one column" width="240"> | <img src="docs/screenshots/humidity.png" alt="The humidity layer, with a sensor that reports a low battery" width="420"> | <img src="docs/screenshots/edit-layout.png" alt="Edit layout: drag sensors and air conditioners, then copy the config" width="420"> |

You draw your home on the page itself: add rooms, drag their corners,
optionally over a picture of the floor plan, then drag the sensors into
place and copy the result into the config file. See
[docs/floor-plan.md](docs/floor-plan.md).

<div align="center">
<img src="docs/screenshots/draw-rooms.gif" width="880" alt="Drawing a flat over a picture of its floor plan: five rooms added as rectangles, the hallway made L-shaped by moving and adding corners, its name moved, then the sensors and the air conditioner dragged into place">
</div>

New sensors are found by themselves. **Find sensors** lists every
thermometer in range; hold one in your hand and its row lights up, so you
know which is which. Every device is listed while you edit: point at a row
to find it on the plan, name it, drag it, or take it off the plan.

<div align="center">
<img src="docs/screenshots/edit-devices.gif" width="880" alt="Editing devices: Find sensors lists every thermometer in range and lights up the one warming in a hand, which gets a name and is dragged onto the plan. Then a sensor is found from its row and renamed, a sensor and the air conditioner are moved, the kitchen sensor is taken off the plan and put back, and Copy config produces the file">
</div>

There is also a native app for macOS, in the menu bar: it can be the whole
setup on one Mac, or a window onto a server. See [The Mac app](#the-mac-app).

All animations and screenshots use made-up readings.

## How it works

- One binary. On Linux it talks to BlueZ over the system D-Bus, so it needs
  `bluetoothd`. It does not need root: the default D-Bus policy lets any
  user start a discovery. On macOS it uses CoreBluetooth; the first run asks
  for Bluetooth access for the terminal (or the app) that starts it. macOS
  does not show device addresses, so there the sensor ID comes from the
  name the sensor sends, such as `TP358S (A1B2)`: the same four characters.
- History goes to SQLite, PostgreSQL or DuckDB, one row per sensor and
  minute (about 525,000 rows a year per sensor).
- The page, a JSON API and Prometheus metrics come from the same process.
- The collector and server can run on separate hosts. The Linux collector
  next to the Bluetooth adapter sends live and recovered readings and polls
  for recovery jobs through the [private collector API](docs/collector-server.md).

## Run it

```sh
docker run -d --name thermopro \
  -v /run/dbus/system_bus_socket:/run/dbus/system_bus_socket \
  -v thermopro-data:/data \
  -p 8080:8080 \
  ghcr.io/denisvmedia/thermopro-monitor:main \
  --database-url sqlite:///data/thermopro.db
```

Open http://localhost:8080. Every thermometer in range shows up as a tile,
named by the four hex digits on its display.

## Name the sensors and draw your home

**The easiest way: ask an AI.** Give ChatGPT, Claude or another assistant a
picture or a description of your floor plan with one of the tested prompts
in [prompts/](prompts/), and it writes the whole config file. A coding agent
on the machine with thermopro-monitor can also find your sensors, ask you
where each one is, and check the file before you restart the service. Then
fine-tune on the page with **Edit layout**.

Give a JSON file with `--config`. The smallest one only names the sensors:

```json
{ "sensors": { "A1B2": { "name": "Living room" }, "C3D4": { "name": "Balcony" } } }
```

`"ignored": ["E5F6"]` next to `sensors` leaves a thermometer out, such as a
neighbor's: it is neither shown nor recorded.

With a `plan` the page draws your rooms instead of tiles. You draw it on
the page: press **Edit layout**, then **Draw rooms**. Add rooms as
rectangles and drag their corners, optionally over a picture of your floor
plan. Then switch to **Place devices**, drag the sensors and air
conditioners where they are, and press **Copy config**: you get the whole
file with the rooms and positions filled in.

[docs/floor-plan.md](docs/floor-plan.md) walks through it step by step and
describes every field, if you prefer to write the plan by hand.

## The Mac app

A menu bar app for macOS 14 or later, written in SwiftUI over the same Rust
core. It shows what the page shows: the parity tests hold its heat map,
tiles and texts to the page's numbers.

| Menu bar | Window |
|---|---|
| <img src="docs/screenshots/mac-popover.png" alt="The Mac app's panel under its menu bar icon, which reads 21.2° 48%: the summary tiles and the plan" width="300"> | <img src="docs/screenshots/mac-window.png" alt="The Mac app's window: thermometers and the air conditioner in the sidebar, the plan and the last day in the middle, the living room's readings and charts on the right" width="560"> |

The Mac app is called **HeatPlan**.

### On its own

The app is the whole setup. It listens to the thermometers over this Mac's
Bluetooth and keeps their history in SQLite on this Mac, in
`~/Library/Containers/uk.vojt.denis.thermopro-monitor/Data/Library/Application Support/ThermoPro Monitor/`.
No server is needed. The app uses the network only to ask the App Store about
the purchase, and to ask a [weather service](docs/weather.md) if you add one.

The first start opens a welcome window. It asks for Bluetooth access, shows
the thermometers as the app hears them, and leads to the floor plan
editor. If Bluetooth
was refused, the panel has a button to the right page of System Settings.
After that the app stays in the menu bar; opening it again from Finder or
Spotlight shows its window.

- The app records while it runs. You can turn on **Open at login** in the
  welcome window or later under **Settings → General**. Open Settings from
  the HeatPlan menu bar panel or press Command-Comma while its window is open.
  Keep the Mac awake and in range of the thermometers. See
  [recovery for supported thermometers](#missed-time).
- Without a config file, every thermometer gets a square of its own. Draw
  the plan with **Edit plan** (below), or load a `config.json` in Settings,
  **Thermometers**.
- **Reset everything…** in Settings, Advanced deletes the plan, the names and
  all settings, and the recorded history if you ask for it. The app then
  starts again as new.
- The app is free for up to four thermometers. One purchase opens the rest,
  here and in [HeatPlan on an iPhone and iPad](#the-iphone-and-ipad-app) with
  the same Apple Account: more thermometers, the history as a CSV file, and a
  server. The history of the thermometers that are not shown is recorded too.
- There are no air conditioners: they need the air conditioner service,
  which only a server is pointed at.

### With a server

The app can read a thermopro-monitor that runs elsewhere instead, as a part
of the full version. The
history, the plan and the names then come from the server, and nothing is
kept on this Mac. The server records also while the Mac sleeps.

Open Settings (Command-comma), **Advanced**. Choose **Server**, type its
address, such as `http://climate:8080`, and press **Connect**. The app keeps
the address only if a thermopro-monitor answers there with everything the app
needs. If not, it says what is wrong and goes on as before.

#### Set up a server

1. Take a computer that is always on and within Bluetooth range of the
   thermometers, such as a Raspberry Pi, and start the server on it, with
   Docker as in [Run it](#run-it).
2. Open its address in a browser, `http://` with the computer's name or IP
   address and `:8080`. The thermometers must show up.
3. Draw the plan there and keep it in the config file, see
   [Name the sensors and draw your home](#name-the-sensors-and-draw-your-home).
4. Type the same address in the app.

The server decides about air conditioners. With `--aircon-url` set on it,
the app shows the units with all their controls (see
[below](#air-conditioners-in-the-app)); without it, the app has nothing
about air conditioners.

The Mac App Store and the direct download have the same app.

### Menu bar

The icon shows the inside average or one thermometer, with its temperature,
its humidity or both (Settings, **Menu Bar**). With an air monitor there is a
CO₂ switch too; for a thermometer it shows the CO₂ of an air monitor in the
same room. With all of them turned off, only the icon stays. A click opens a
panel with the summary tiles, the most important tip and the plan. A click on a
room, or **Open window**, opens the window on that room. The readings refresh
every 30 seconds.

With a [weather service](docs/weather.md) the panel can show **What to wear**
in place of the plan. **Opens with** in Settings, **Menu Bar** says what it
shows first: the floor plan, what to wear, or what you used last.

### The window

- **Sidebar**: every thermometer with its reading, and a server's air
  conditioners.
- **Toolbar**: the layer the plan colors (temperature or humidity), **Tips** for
  the whole home, **Edit plan**, and the button that shows or hides the device panel.
- **Middle**: the tiles, the heat map and the timeline. A room without a
  thermometer is hatched, and its color is estimated from the rooms around
  it. A running air conditioner shows its airflow and warms or cools the air
  in front of it on the map. A click on a room's face opens what is off in the
  room and [what to do](docs/comfort.md). With a weather service, a click on the
  **Outside** tile opens [what to wear](docs/weather.md). The timeline replays a period from 6 hours to
  all the history; Space plays it, and the slider picks a moment.
- **Device panel**: the chosen thermometer's temperature and its change in
  the last hour, humidity, dew point, water in the air, battery and signal,
  and its history chart for a range you choose. The button next to the
  range shows the chart large over the window, and Esc closes it.
- **Charts**: the pointer shows the same moment on all charts. As on the
  page, drag over a chart to zoom into a span, scroll to see more or less
  time around the pointer, and scroll sideways, hold Shift or drag with the
  middle button to move in time. A double-click steps back, and a click on a
  series under the charts hides it. The window also has fields for any span.

While one of its windows is open, the app has a Dock icon and is in
Command-Tab, so a window behind another app can be found again; with the
last one closed, it is back in the menu bar only.

### Air conditioners in the app

With a server that has `--aircon-url` set, an air conditioner's panel shows its state, the room and outside temperatures, and the energy it
used. It has the controls too: power, the target temperature, the mode and
the fan speed. A change is sent after a short pause, so a few presses become
one command, and the panel shows it as pending until the unit confirms it.

Who may change them follows the server's `--control`:

- `open`: anyone, the app included.
- `header`: the panel is view only until you press **Sign in…**. The
  server's sign-in page (oauth2-proxy and what stands behind it) opens in a
  sheet of the app. The app keeps the session and brings it back at the next
  start; **Sign out** forgets it. The sheet is a browser inside the app, so
  Safari's saved passwords and passkeys may not be offered there.
- `off`: view only.

### The floor plan in the app

**Edit plan** opens the app's own plan editor, in a window of its own. With
a server it opens the server's page in your browser instead, since the plan
lives in the server's config file there.

<img src="docs/screenshots/mac-editor.png" width="880" alt="The Mac app's plan editor: the example flat with the living room picked and its corners shown, the outer walls around all rooms, thermometers with their readings; on the right the room's name, outside and name settings, and the list of thermometers to place">

- **Rooms.** **Draw room** and drag a rectangle, or **Add room** in the
  inspector. Drag a room to move it with its name and thermometers, drag
  its corners to shape it, and double-click a wall to add a corner. Delete
  removes the picked corner or room. With **Snap** on, corners stay on a
  grid and stick to the corners of other rooms. The inspector names the
  room, marks it as outside (a balcony or loggia) and turns its name.
- **Outer walls.** **Add outer walls** draws them along the outside edge of
  all rooms; for rooms with straight walls this is the exact outline of the
  flat. Click a wall to pick them, then drag corners or the whole outline,
  double-click a wall to add a corner. The heat map takes the outside
  temperature through these walls.
- **Thermometers.** The inspector lists every thermometer the app hears,
  with its reading, so warming one in your hand shows which it is. Name it,
  **Place** it, and drag it into its room.
- **Trace picture…** puts a picture of your floor plan under the rooms, to
  draw over it. Drag an empty spot to move it; the inspector sets its size
  and opacity. The picture stays on this Mac and is not part of the config.
- Without a plan, the editor starts with a simple flat and a guide of four
  steps above it. **Guide** in the toolbar shows or hides it.
- **Use this plan** (Command-S) keeps the plan and the names as the app's
  config file, after the same checks the server makes. Undo and Redo
  (Command-Z, Shift-Command-Z) step through the changes.
- The **Config** menu starts from a `config.json` you already have, such as
  a server's (**Open config…**, **Paste config**), or copies the whole
  config for a server's config file (**Copy config**): a plan kept in the
  app stays on this Mac.
- The app finds the thermometers by itself: they send their readings to
  everyone in range, with no pairing. Each goes by the four characters on
  its display. Not sure which one it is? Hold it in your hand: in a minute or
  so its row lights up in the list.
- A thermometer that was heard once stays in the list and on the plan, marked
  as offline while it is silent. Its **…** menu ignores it, if it is a
  neighbor's, or deletes it with its history. Ignored ones are neither shown
  nor recorded; the list at the bottom brings them back.
- Air conditioners in a server's config stay in the file and move with their
  rooms, but the editor does not show them: place them on the server's page.

Settings also has the appearance: System, Light or Dark. Building the app,
signing it and its files are described in [macos/README.md](macos/README.md).

## The iPhone and iPad app

HeatPlan for iOS and iPadOS 17 or later has the same plan, timeline, charts
and plan editor, made for fingers. It is in `ios/` and shares the Rust core
and most of the SwiftUI code (`apple/Shared/`) with the Mac app.

| The plan | One room | On an iPad |
| --- | --- | --- |
| <img src="docs/screenshots/ios-phone.png" alt="The iPhone app: the plan as a heat map, the last day under it, then the averages and the list of rooms" width="220"> | <img src="docs/screenshots/ios-room.png" alt="The kitchen on the iPhone: its temperature, humidity, dew point, water in air, battery and signal, and its chart" width="220"> | <img src="docs/screenshots/ios-pad.png" alt="The iPad app: the plan large, with the timeline and the list of rooms under it" width="360"> |

- A tap on a room's face opens how it feels and
  [what to do](docs/comfort.md). The bulb collects the tips of all rooms. With a
  weather service, a tap on **Outside** opens [what to wear](docs/weather.md).
- It listens to the thermometers over the device's own Bluetooth, with no
  server and no account. iOS lets it hear them **only while the app is open**.
  When you open it, it reads the time in between from the thermometers that
  remember it, see [Missed time](#missed-time).
- A plan drawn on the Mac opens on the phone: send the config file with
  AirDrop or Files, then Settings, **Open a plan**. It works the other way
  too.
- Settings, **Advanced** can point it to a server instead, as in the Mac app.
  The history then has no gaps, and air conditioners appear if the server has
  them.
- The temperatures are in °C or °F, as the region of the device has it, or as
  chosen in Settings. Settings also saves the whole history as a **CSV file**.
  The Mac app has both too.
- The app is free for up to four thermometers. One purchase opens the rest:
  more thermometers, widgets, the CSV file and a server. The same purchase
  opens the full version of the Mac app.
- **Widgets** show one room, the plan, or inside and outside on the lock
  screen. They always say when the reading was heard: over Bluetooth new ones
  come only while the app is open. With a server the widgets ask it
  themselves, about every half hour.
- **Look at an example** on the first screen shows a made-up home, for a look
  without thermometers.

### Missed time

HeatPlan can recover missed readings from a TP358S and supports the TP357S on
a best-effort basis. These models store up to 20 days of minute readings.

- HeatPlan tries to fill gaps larger than five minutes. It leaves thermometer
  clocks alone by default.
- Some firmware requires a clock update before sharing stored readings.
  Enable **Set thermometer clocks** in Settings to use the local time of
  your Mac, iPhone, or iPad for those reads. On iPhone and iPad, the switch
  is in **History**. Live readings are recorded with either setting.
- The most recent day comes first. The thermometer must stay in range during
  the read. If it does not answer, the app tries again later. Readings the app
  heard live are kept.
- On the Mac or iPhone, **Set thermometer clock** under the selected
  thermometer's chart sends a one-time update while **Set thermometer
  clocks** is off. It leaves the global setting off.
- The Linux or macOS server reads history on the host that owns the Bluetooth
  adapter. Set `--no-thermometer-history` (or `THERMOPRO_NO_THERMOMETER_HISTORY=true`)
  to disable it, or enable clock writes with `--sync-thermometer-clocks`
  (or `THERMOPRO_SYNC_THERMOMETER_CLOCKS=true`) if a sensor needs them.
- For a separate Linux Bluetooth host, use the [collector/server setup](docs/collector-server.md).
  The collector prioritizes live readings and recovers gaps in the range shown
  by the web chart. It sends readings and recovered history through the server's
  private API. The server plans recovery and owns the main database.

[docs/ios-release.md](docs/ios-release.md) tells how to run it on your own
iPhone and how it is released. [docs/privacy.md](docs/privacy.md) is the
privacy policy of both apps.

## Air monitors

HeatPlan reads CO₂, temperature and humidity from a Temtop C1+. It does not
send them in its advertisements like a thermometer does, so HeatPlan connects
to it for a few seconds every five minutes. Because of that, a monitor is read
only after you choose it. Its sensor ID is the last four digits of its serial
number.

- **Server or collector**: `--temtop 9012`, repeated or separated by commas
  for several monitors. The option belongs on the host with the Bluetooth
  adapter. A monitor in range that is not chosen is named once in the log.
- **Mac, iPhone and iPad**: **Air monitors** in Settings lists the ones in
  range. On a Mac it is in the **Thermometers** tab.
  The Android app shows CO₂ from a server and does not read monitors itself.
- Place the monitor in a room like any thermometer. If the room has several
  devices, the panel on the web page lets you choose between them.
- Below 1000 ppm the air counts as fresh, up to 2000 ppm as stuffy, and above
  that as bad.
- The monitor accepts one connection at a time. While the Temtop app is
  connected to it, HeatPlan cannot read it and tries again a minute later. If
  that fails too, the pauses get longer, up to four intervals: each attempt
  costs time in which the thermometers may not be heard.
- The monitor itself stores a record every half hour. HeatPlan takes these
  records at each read and fills the gaps with them, for example after the
  computer was off. The monitor gives out each record **only once**, so the
  Temtop app will not get the ones that HeatPlan took. To leave them to the
  app, set `--no-thermometer-history`; that also turns off the recovery of
  thermometer history.
- HeatPlan does not change the monitor's clock, which may be wrong. It compares
  it with its own at each read and corrects the times of the records.
- Some Bluetooth controllers cannot scan while they are connected. The
  thermometers are then not heard for the few seconds of each read. With the
  [recovery helper for a BCM4377](docs/collector-server.md#how-delivery-and-recovery-work)
  the controller is also reset after each read, and the thermometers can be
  silent for about half a minute. Keep the interval at five minutes or more
  there: at one minute they could be silent almost half of the time.

Only the C1+ is supported. The protocol is described in
[temtop-cli](https://github.com/denisvmedia/temtop-cli/blob/main/docs/protocol.md).

## Several Bluetooth adapters

A second adapter helps when some rooms are too far away, or when the only one
cannot listen while it is connected. On Linux the server and the collector can
use several at once:

```sh
thermopro-monitor --adapter hci0,hci1
thermopro-monitor --adapter all                                  # also those plugged in later
thermopro-monitor --adapter hci0,hci1 --connect-adapter hci1     # hci0 only listens
```

- All of them listen. A sensor that several adapters hear is recorded once.
- Only one connects at a time, to an air monitor or for the history of a
  thermometer, and the others go on listening. It is the one with the
  strongest signal; if it fails, the next one tries.
- The numbers can change when an adapter is plugged in again. An address such
  as `00:00:5E:00:53:01`, shown by `bluetoothctl list`, does not.
- Put a USB adapter on an extension cable, closer to the rooms that are hard to
  hear and away from USB 3 ports, which disturb Bluetooth.
- If one adapter goes deaf after a connection, like the
  [BCM4377](docs/collector-server.md#how-delivery-and-recovery-work), let only
  the other one connect. Then no controller reset is needed.

macOS gives programs one Bluetooth radio, whatever is plugged in, so the Mac
app cannot do this. Connect it to a server on Linux instead.

## Options

| Option | Default | Meaning |
|---|---|---|
| `--database-url` | `sqlite://thermopro.db` | `sqlite://PATH`, `postgres://...`, `duckdb://PATH` (build with `--features duckdb`), or `none` |
| `--config` | | The JSON file above |
| `--known-only` | off | Record only the sensors in the config file |
| `--scanner` | `local` | Local Bluetooth, `none`, or the URL of an older scanner's metrics port for legacy live polling |
| `--collector-listen` | | Server-only private collector API address. Requires `--scanner none` and a database |
| `--collector-server` | | Run a Linux collector pointed at this base URL |
| `--collector-id` | | Stable identity configured on both processes |
| `THERMOPRO_COLLECTOR_TOKEN` | | Shared collector credential, at least 32 visible ASCII characters |
| `--collector-spool` | | Persistent SQLite outbox path on the collector |
| `--listen` | `0.0.0.0:8080` | The page and the API |
| `--metrics-listen` | | A second address for `/metrics`, `/healthz` and `/api/live` only |
| `--interval` | `60` | Seconds between stored samples |
| `--adapter` | BlueZ's default | The Bluetooth adapters on Linux, by name or address, or `all`, see [Several Bluetooth adapters](#several-bluetooth-adapters) |
| `--connect-adapter` | every adapter | Those of them that connect to devices; the others only listen |
| `--temtop` | | The last four digits of a Temtop C1+'s serial number, see [Air monitors](#air-monitors) |
| `--temtop-interval` | `300` | Seconds between two readings of an air monitor, 60 to 480 |
| `--aircon-url` | | The air conditioner service, see below |
| `--control` | `open` | Who may change the air conditioners: `open`, `header` or `off` |
| `--user-header` | `X-Forwarded-User` | With `--control header`: the header your authenticating proxy sets |

Every option can also be set as an environment variable: `THERMOPRO_` plus
the name in capitals, such as `THERMOPRO_DATABASE_URL`.

## Air conditioners

`--aircon-url` points at a service that answers `GET /api/units` with
`{"connected": true, "units": [{"name": ..., "status": "ON", "mode": "HEAT",
"temperature": 23, ...}]}` and takes changes as `POST /api/units/{name}` with
a JSON body such as `{"temperature": 22}`. Units appear on the plan where the
config places them, with airflow when they run.

With `--control header`, put an authenticating proxy such as oauth2-proxy in
front. Let it pass every `GET` without a login and require one for
`POST /api/ac/...`. The page asks `/oauth2/userinfo` whether you are signed
in and links to `/oauth2/start` otherwise (both can be changed).

## Metrics

`thermopro_temperature_celsius`, `thermopro_humidity_percent`,
`thermopro_battery_percent` (a thermometer reports 1, 50 or 100),
`thermopro_co2_ppm` (air monitors only), `thermopro_rssi_dbm`,
`thermopro_last_seen_timestamp_seconds` and `thermopro_advertisements_total`
per sensor, `thermopro_sensor_configured` for each sensor in the config,
`thermopro_scanning` and `thermopro_store_write_errors_total`.

A useful alert: a configured sensor that has sent nothing for 30 minutes
usually has a dead battery.

```promql
max by (sensor, name) (thermopro_sensor_configured)
  unless on (sensor) (time() - max by (sensor) (thermopro_last_seen_timestamp_seconds) < 1800)
```

## Build

```sh
cargo test                     # SQLite and the logic
cargo test --features duckdb   # also DuckDB
THERMOPRO_TEST_POSTGRES=postgres://... cargo test   # also PostgreSQL (an empty database)
docker build -t thermopro-monitor .
```

Linux builds need `libdbus-1-dev` and `pkg-config`. macOS builds need
nothing extra. On other systems the program builds and serves stored data,
without scanning.

## Credits

The frame format follows [thermopro-ble](https://github.com/Bluetooth-Devices/thermopro-ble)
and bleparser (both MIT).

## Trademarks and warranty

This is an independent project. It is not affiliated with, endorsed by or
supported by ThermoPro, TempPro or iTronics Co., Limited. ThermoPro is a
trademark of its owner; the name only says which thermometers the program
works with. Readings can be late, missing or wrong: do not rely on them for
health, food or safety. There is no warranty, as the license says.

## License

- **The server, the page and the core** (everything outside the folders
  below) are open source under the [MIT license](LICENSE).
- **The HeatPlan apps for Android, Mac, iPhone and iPad** (`android/`,
  `apple/`, `ios/` and `macos/`) are source-available under the
  PolyForm Strict License 1.0.0 (`PolyForm-Strict-1.0.0`).
  See the [Android license](android/LICENSE) and the [Apple license](apple/LICENSE).
  You may read the code, and build and use the apps
  for personal and other noncommercial purposes. Changing them, sharing
  copies, reusing their code and any commercial use need written permission
  from the author.

Earlier versions published under MIT retain that license. The license texts
govern use of the software.
