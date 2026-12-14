# HeatPlan for macOS

A menu bar app, the Mac side of thermopro-monitor. What it does on its own and with a server, the air
conditioner controls and the plan editor are described in
the main README, under [The Mac app](../README.md#the-mac-app). This file is
about how it is built.

![The window: thermometers in the sidebar, the plan and the last day in the middle, the chosen room on the right](../docs/screenshots/mac-window.png)

The app draws natively with SwiftUI. The data and the scene come from the
Rust core through [UniFFI](https://mozilla.github.io/uniffi-rs/): `ffi/`
builds a static library and generates its Swift bindings. The scene is the
one the parity tests compare with the web page (see `parity/README.md`), so
the app shows what the page shows.

## Screenshots

`scripts/screenshots.sh` takes `docs/screenshots/mac-window.png`,
`mac-popover.png`, `mac-editor.png`, `mac-chart.png` and the Settings from
the screen, against a local server with made-up readings (`scripts/demo/`). It needs screen recording for the shell, so CI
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
open "build/xcode/Build/Products/Debug/HeatPlan.app"
```

A local build is signed ad hoc and needs no Apple account. The App Store
and the signed download get the same `Release` build with another signature.
See the [Mac App Store release checklist](../docs/macos-signing.md#mac-app-store-release-checklist).

The purchase needs the App Store. In a run from Xcode, `ios/HeatPlan.storekit`
stands in for it, and buying costs nothing. A build started in another way is
the free version.

A server needs the full version too: buy it in a run from Xcode, then connect
in Settings, Advanced.

## Files

| File | What it does |
|---|---|
| `ThermoProMonitor/App.swift` | The menu bar item, the windows and Settings |
| `ThermoProMonitor/LoginItem.swift` | The switch that opens the app at login |
| `ThermoProMonitor/Sizes.swift` | Keeps windows within a small screen |
| `ThermoProMonitor/About.swift` | The About window, with the open source components and their licenses |
| `ThermoProMonitor/Legal.swift` | The notice that this is an independent app |
| `ThermoProMonitor/Welcome.swift` | The first start: Bluetooth, the thermometers found, the way to Settings |
| `../apple/Shared/Purchase.swift` | The purchase, shared with the iPhone and iPad app |
| `ThermoProMonitor/FullVersion.swift` | Settings, Full version: what there is to buy, and the thermometers the free version shows |
| `ThermoProMonitor/AdvancedSettings.swift` | Settings, Advanced: a server, kept only after a check |
| `ThermoProMonitor/Store.swift` | The chosen source and view; asks the core for scenes, sends air conditioner changes, keeps the sign-in session |
| `ThermoProMonitor/PlanScene.swift` | The scene as Swift types |
| `ThermoProMonitor/PlanView.swift` | Draws the plan, as `drawHeat` and `drawPlan` on the page, and the airflow |
| `ThermoProMonitor/Popover.swift` | The menu bar panel, tiles, legend |
| `ThermoProMonitor/Window.swift` | The window: sidebar, timeline, device panel, air conditioner panel |
| `ThermoProMonitor/PanelView.swift` | The chosen thermometer and its chart |
| `ThermoProMonitor/HistoryChart.swift` | The history chart, and the mouse over it |
| `ThermoProMonitor/ChartModel.swift` | What the chart shows: zoom, moving in time, loading |
| `ThermoProMonitor/ChartSheet.swift` | The chosen room's history, large over the window |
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
| `scripts/editor-test.sh` | Tests the plan editor's model with `Tests/PlanEditor` |
| `Icon/icon.svg` | The app icon: a floor plan in the heat map's colors, with a thermometer for the wall between the rooms |
| `scripts/licenses.py` | Lists what is linked into the app, with the licenses, for the About window |
| `scripts/icon.sh` | Renders `Icon/icon.svg` into `ThermoProMonitor/Assets.xcassets` at every size |
