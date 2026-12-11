# ThermoPro Monitor for macOS

A menu bar app. What it does, its two modes (this Mac's Bluetooth or a
server), the air conditioner controls and the plan editor are described in
the main README, under [The Mac app](../README.md#the-mac-app). This file is
about how it is built.

![The window: thermometers in the sidebar, the plan and the last day in the middle, the chosen room on the right](../docs/screenshots/mac-window.png)

The app draws natively with SwiftUI. The data and the scene come from the
Rust core through [UniFFI](https://mozilla.github.io/uniffi-rs/): `ffi/`
builds a static library and generates its Swift bindings. The scene is the
one the parity tests compare with the web page (see `parity/README.md`), so
the app shows what the page shows.

## Two builds

The `Release` configuration is the full app. The `AppStore` configuration
is the standalone app for the Mac App Store: only this Mac's Bluetooth, no
server mode, no air conditioners and no network access. It sets the build
setting `STANDALONE=YES`, which does three things:

- `scripts/rust.sh` builds the Rust core without its `server` feature, so
  it has no HTTP client (`reqwest`) and no server or air conditioner calls.
- Swift compiles with the `STANDALONE` condition, which leaves out the
  server mode, the air conditioner panel and the sign-in sheet (WebKit).
- The app is signed with `Standalone.entitlements`, which has no
  `com.apple.security.network.client`.

```sh
xcodebuild -project ThermoProMonitor.xcodeproj -scheme ThermoProMonitor \
  -configuration AppStore -derivedDataPath build/xcode build
```

`scripts/check-standalone.sh` builds it and checks the result: App Sandbox
on, no network entitlement, no WebKit, no HTTP client in the binary. CI
runs it, and `scripts/distribution.sh mac-app-store` builds the `AppStore`
configuration and runs the same check.

## Screenshots

`scripts/screenshots.sh` takes `docs/screenshots/mac-window.png`,
`mac-popover.png`, `mac-editor.png` and `mac-chart.png` from the screen, against a local server with made-up
readings (`scripts/demo/`). It needs screen recording for the shell, so CI
runs it: put the `ci-screenshots` label on a pull request, and the
`screenshots` workflow keeps the pictures as an artifact of the run.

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
| `ThermoProMonitor/App.swift` | The menu bar item, the windows and Settings |
| `ThermoProMonitor/Store.swift` | The chosen source and view; asks the core for scenes, sends air conditioner changes, keeps the sign-in session |
| `ThermoProMonitor/PlanScene.swift` | The scene as Swift types |
| `ThermoProMonitor/PlanView.swift` | Draws the plan, as `drawHeat` and `drawPlan` on the page, and the airflow |
| `ThermoProMonitor/Popover.swift` | The menu bar panel, tiles, legend |
| `ThermoProMonitor/Window.swift` | The window: sidebar, timeline, device panel, air conditioner panel |
| `ThermoProMonitor/PanelView.swift` | The chosen thermometer and its chart |
| `ThermoProMonitor/HistoryChart.swift` | The history chart, and the mouse over it |
| `ThermoProMonitor/ChartModel.swift` | What the chart shows: zoom, moving in time, loading |
| `ThermoProMonitor/ChartWindow.swift` | The chosen room's history in a window of its own |
| `ThermoProMonitor/AirConditioners.swift` | Air conditioner state and commands |
| `ThermoProMonitor/SignIn.swift` | The server's sign-in page in a sheet |
| `ThermoProMonitor/PlanEditor.swift` | The plan editor's window: the drawing and its drags, the inspector |
| `ThermoProMonitor/PlanEditorModel.swift` | The plan editor's state: changes, undo, snapping, the picture to trace |
| `ThermoProMonitor/PlanDoc.swift` | The config file as Swift types, and the geometry of the editor (outer walls along the rooms) |
| `ThermoProMonitor/Screenshots.swift` | Opens the window or the panel for `scripts/screenshots.sh` |
| `ThermoProMonitor/Colors.swift` | The heat scale and dots as the scene gives them; system colors for the rest |
| `ThermoProMonitor/Bluetooth.swift` | Asks for Bluetooth access |
| `scripts/rust.sh` | Builds `ffi/` for Xcode's architectures and generates the bindings |
| `scripts/screenshots.sh` | Takes the docs' screenshots against made-up readings (`scripts/demo/`) |
| `scripts/chart-test.sh` | Tests the chart's model with `Tests/Chart` |
| `scripts/editor-test.sh` | Tests the plan editor's model with `Tests/PlanEditor`, in both builds |
| `scripts/check-standalone.sh` | Builds the `AppStore` configuration and checks it has no network access |
| `Icon/icon.svg` | The app icon: a floor plan in the heat map's colors, with a thermometer for the wall between the rooms |
| `scripts/icon.sh` | Renders `Icon/icon.svg` into `ThermoProMonitor/Assets.xcassets` at every size |
| `ThermoProMonitor/Standalone.entitlements` | The standalone build's sandbox: Bluetooth and opened files, no network |
