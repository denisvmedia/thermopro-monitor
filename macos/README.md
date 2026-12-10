# ThermoPro Monitor for macOS

A menu bar app. The icon shows a reading you choose in Settings: the inside
average or one thermometer, its temperature, its humidity or both. A click
opens a panel with the summary tiles and the plan; **Open Window** (or a click
on a room) opens a window with the layers, the last 24 hours and the room's
readings and chart.

![The window: thermometers in the sidebar, the plan and the last day in the middle, the chosen room on the right](../docs/screenshots/mac-window.png)

The app draws natively with SwiftUI. The data and the scene come from the
Rust core through [UniFFI](https://mozilla.github.io/uniffi-rs/): `ffi/`
builds a static library and generates its Swift bindings. The scene is the
one the parity tests compare with the web page (see `parity/README.md`), so
the app shows what the page shows.

## Where the readings come from

- **This Mac's Bluetooth** (the default). The app scans for the thermometers
  itself and keeps their history in its container. At the first start macOS
  asks to allow Bluetooth. If it was refused, the panel has a button that
  opens the right page of System Settings. Without a config file every
  thermometer gets a square of its own; Settings can load the same
  `config.json` the server uses.
- **Server**. The app reads another thermopro-monitor's API, such as
  `http://climate:8080`.

## The floor plan

**Edit Plan** in the window's toolbar opens the web page's plan editor
(see `docs/floor-plan.md`). With a server, that is the server's own page in
your browser, and the plan goes into the server's config file as usual.
Over Bluetooth, the same page opens in a window of the app, fed by the app's own
readings. **Use This Plan** keeps the config the page would copy as the
app's config file, and the app restarts with it.
**Open Config…** and **Paste Config** start the editor from a config you
already have, such as the server's `config.json` or the text of Copy config.
That config stays on this Mac. For a server, **Copy Config** copies the
whole config; put it into the server's config file and restart the service.

## Screenshots

`scripts/screenshots.sh` takes `docs/screenshots/mac-window.png` and
`mac-popover.png` from the screen, against a local server with made-up
readings (`scripts/demo/`). It needs screen recording for the shell, so CI's
`screenshots` job runs it and keeps the pictures as an artifact.

## Build and run

You need Xcode, Rust (`cargo`; the build uses whatever `cargo` comes first in
your `PATH`, then Homebrew's) and [XcodeGen](https://github.com/yonaskolb/XcodeGen).

```sh
cd macos
./scripts/rust.sh        # builds the Rust core and the Swift bindings into Generated/
xcodegen generate        # writes ThermoProMonitor.xcodeproj
open ThermoProMonitor.xcodeproj
```

Then Run in Xcode. Xcode runs `scripts/rust.sh` before every build, so a
change in the Rust code is picked up. From the command line:

```sh
xcodebuild -project ThermoProMonitor.xcodeproj -scheme ThermoProMonitor \
  -configuration Debug -derivedDataPath build/xcode build
open "build/xcode/Build/Products/Debug/ThermoPro Monitor.app"
```

A local build is signed ad hoc and needs no Apple account. For the App
Store and for signed downloads, see `docs/macos-signing.md`.

To try the server mode once without changing the saved settings, pass the
settings as arguments:

```sh
open "build/xcode/Build/Products/Debug/ThermoPro Monitor.app" \
  --args -source server -serverURL http://climate:8080
```

## Files

| File | What it does |
|---|---|
| `ThermoProMonitor/App.swift` | The menu bar item, the window and Settings |
| `ThermoProMonitor/Store.swift` | The chosen source and view; asks the core for scenes |
| `ThermoProMonitor/PlanScene.swift` | The scene as Swift types |
| `ThermoProMonitor/PlanView.swift` | Draws the plan, as `drawHeat` and `drawPlan` on the page |
| `ThermoProMonitor/Popover.swift` | The panel and the window layout, tiles, legend, timeline |
| `ThermoProMonitor/PanelView.swift` | The selected room and its chart |
| `ThermoProMonitor/Bluetooth.swift` | Asks for Bluetooth access |
| `scripts/rust.sh` | Builds `ffi/` for Xcode's architectures and generates the bindings |
