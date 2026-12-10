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

## Screenshots

`scripts/screenshots.sh` takes `docs/screenshots/mac-window.png` and
`mac-popover.png` from the screen, against a local server with made-up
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
| `ThermoProMonitor/AirConditioners.swift` | Air conditioner state and commands |
| `ThermoProMonitor/SignIn.swift` | The server's sign-in page in a sheet |
| `ThermoProMonitor/PlanEditor.swift` | The page's plan editor in a window, over Bluetooth |
| `ThermoProMonitor/Screenshots.swift` | Opens the window or the panel for `scripts/screenshots.sh` |
| `ThermoProMonitor/Colors.swift` | The heat scale and dots as the scene gives them; system colors for the rest |
| `ThermoProMonitor/Bluetooth.swift` | Asks for Bluetooth access |
| `scripts/rust.sh` | Builds `ffi/` for Xcode's architectures and generates the bindings |
| `scripts/screenshots.sh` | Takes the docs' screenshots against made-up readings (`scripts/demo/`) |
