<div align="center">

<img src="docs/readme/icon.png" width="128" alt="">

# HeatPlan

**Your home has moods. Now it has a map for them.**

A few ThermoPro thermometers in, a live floor plan out.<br>
No cloud and no account. The thermometers do not even need pairing.

[![CI](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/denisvmedia/thermopro-monitor/actions/workflows/ci.yml)
[![Runs on](https://img.shields.io/badge/runs%20on-Linux%20%7C%20macOS%20%7C%20iOS%20%7C%20Android-ff8a4c)](#on-every-screen-you-own)
[![Container](https://img.shields.io/badge/container-ghcr.io-5cc8ff)](https://github.com/denisvmedia/thermopro-monitor/pkgs/container/thermopro-monitor)
[![Made with Rust](https://img.shields.io/badge/made%20with-Rust-f5d061)](docs/server.md#build)
[![License: MIT, apps PolyForm Strict](https://img.shields.io/badge/license-MIT%2C%20apps%20PolyForm%20Strict-6fe0b0)](#license)

<img src="docs/readme/hero.webp" width="880" alt="The page of a made-up home. A pointer drags the time slider through a day, and the heat map changes with it: a cool night, sun at noon, dinner in the kitchen. Then it opens the card about the outside with a girl and a boy in winter coats under an umbrella, the tips for the home, and the humidity layer.">

[**Run it**](#run-it) ·
[Mac](docs/mac-app.md) ·
[iPhone and iPad](docs/ios-app.md) ·
[Android](android/README.md) ·
[All docs](#docs)

<sub>Every picture here is the real thing with made-up readings.</sub>

</div>

## The tour

### See which room is cooking

The plan is a heat map, and the slider is a time machine. Drag it and watch the
last 24 hours: the sun crosses the living room, dinner heats up the kitchen,
somebody opens the bedroom window. Then switch to humidity and find out where
the shower went.

### Every room gets a face

<p align="center">
<img src="docs/readme/plan.webp" width="760" alt="The floor plan with a face on every room. The card of the kitchen is open: comfortable temperature, damp, stuffy, and the advice to open a window for five minutes.">
</p>

Happy, meh, or not okay. A face sums up temperature, humidity and CO₂, and a tap
on it says what to do. It checks the air outside first: if an open window would
make things worse, it does not send you to the window.
[How it decides](docs/comfort.md)

### Outfit check

<img src="docs/readme/wear.webp" align="right" width="300" alt="The card about the outside while the weather changes from 31 degrees to minus 9: the girl and the boy go from a summer dress and shorts through T-shirts, sweaters and raincoats to down coats and scarves.">

Two kids stand at the door and wear what you should. Shorts at 30 °C, a down
coat at −10 °C, sunglasses when the sun means it.

- Rain on the way: they share an umbrella.
- Rain and strong wind: raincoats. The umbrella would not survive.
- Colder later: a note to take a layer.
- Zero thermometers at home: this part works anyway.

It looks ten hours ahead, so it covers the way back too.

The weather is **off until you turn it on**, and you choose the service.
HeatPlan understands MET Norway, Open-Meteo and Bright Sky.
[Set it up](docs/weather.md)

<br clear="right">

<p align="center">
<img src="docs/readme/outfits.webp" width="880" alt="Eight outfits side by side, from sun hats and sunglasses at 26 degrees and up to down coats, scarves and mittens far below zero, with an umbrella, and raincoats for a storm.">
</p>

### Stuffy is a number

Add a Temtop C1+ air monitor and the plan knows about CO₂. Below 1000 ppm the
air is fresh. Above 2000 ppm, open a window. Yes, now.
[Air monitors](docs/air-monitors.md)

### It remembers everything

One reading a minute from every sensor, kept forever, in SQLite or PostgreSQL.
Scroll back to last winter whenever you like. If the computer was off, some
thermometers still have the last 20 days, and HeatPlan asks them for the part it
missed. [Missed time](docs/missed-time.md)

## On every screen you own

<p align="center">
<img src="docs/readme/screens.webp" width="880" alt="HeatPlan on three devices: the window of the Mac app with the thermometers, the plan and the charts, and in front of it an iPhone and an Android phone with the same kind of plan.">
</p>

| | Reads the thermometers itself | Shows a server | |
|---|:---:|:---:|---|
| **Web page** | through the server | yes | Any browser, phones too |
| **Mac** | yes | yes | [Menu bar app](docs/mac-app.md), macOS 14 or later |
| **iPhone and iPad** | while it is open | yes | [With widgets](docs/ios-app.md), iOS 17 or later |
| **Android** | yes | yes | [Phones and tablets](android/README.md), Android 8 or later |

One Mac or one phone is enough to start. Put the server on a Raspberry Pi when
you want the history without gaps and the same home on all screens. The Mac,
iPhone and iPad apps are free for up to four thermometers, and one purchase opens
the rest.

On a Mac it lives in the menu bar: one click for the plan, one more for the
outfit.

<p align="center">
<img src="docs/readme/mac-panel.webp" width="760" alt="The panel under the Mac's menu bar icon, twice: with the floor plan, and with what to wear.">
</p>

## Draw your place

<p align="center">
<img src="docs/screenshots/draw-rooms.gif" width="640" alt="Drawing a flat over a picture of its floor plan: five rooms added as rectangles, the hallway made L-shaped by moving and adding corners, its name moved, then the sensors and the air conditioner dragged into place">
</p>

Trace a picture of your floor plan: add rooms, pull the corners, drop the
sensors where they hang. If you forgot which one is which, hold it in your hand:
its row lights up. [Step by step](docs/floor-plan.md)

Being too lazy to draw is fine too. Give ChatGPT, Claude or another assistant a
photo of the floor plan and one of [these prompts](prompts/), and it writes the
config file.

## Run it

```sh
docker run -d --name thermopro \
  -v /run/dbus/system_bus_socket:/run/dbus/system_bus_socket \
  -v thermopro-data:/data \
  -p 8080:8080 \
  ghcr.io/denisvmedia/thermopro-monitor:main \
  --database-url sqlite:///data/thermopro.db
```

Open http://localhost:8080. Every thermometer in range shows up by itself, named
by the four characters on its display. That is the whole setup. Rooms, names and
the rest can wait.

You need Linux with Bluetooth (BlueZ) for this. On a Mac, use the
[app](docs/mac-app.md) or [build the server](docs/server.md#build).

### Set up a server

For the apps, the server is one address to type:

1. Take a computer that is always on and within Bluetooth range of the
   thermometers, such as a Raspberry Pi, and start the server on it with Docker
   as above.
2. Open its address in a browser, `http://` with the computer's name or IP
   address and `:8080`. The thermometers must show up.
3. Draw the plan there and keep it in the config file, see
   [Name the sensors and draw your home](docs/server.md#name-the-sensors-and-draw-your-home).
4. Type the same address in the app: Settings, **Advanced**, **Server**.

If the rooms are far from that computer, a
[second adapter](docs/server.md#several-bluetooth-adapters) or a
[collector on another host](docs/collector-server.md) brings them in.

## Plays well with

| | |
|---|---|
| **ThermoPro** TP357, TP358, TP359, TP393 and similar | Temperature and humidity. They broadcast their readings, so there is nothing to pair |
| **Temtop C1+** | [CO₂](docs/air-monitors.md), temperature and humidity |
| **Air conditioners** | On the same map, with their controls, through [a small service of yours](docs/server.md#air-conditioners) |
| **Prometheus** | [`/metrics`](docs/server.md#metrics) for your Grafana and your alerts |
| **PostgreSQL, SQLite, DuckDB** | [The history](docs/server.md#options) lives where you want it |

## Under the hood

One Rust core does the thinking: Bluetooth, the history, the heat map, the
advice. The server is a single binary with the page built in. The apps are native
(SwiftUI and Jetpack Compose) and draw the same scene from the same core, and
tests hold them to the numbers of the page.

Your readings stay at home. A weather service is asked only after you add one,
and it gets the place, rounded to about 1 km, and no readings.

## Docs

| | |
|---|---|
| [The server](docs/server.md) | Config file, options, several Bluetooth adapters, air conditioners, metrics, build |
| [Draw your floor plan](docs/floor-plan.md) | Step by step, with videos |
| [Comfort](docs/comfort.md) and [weather](docs/weather.md) | What the faces and the outfits mean |
| [Air monitors](docs/air-monitors.md) and [missed time](docs/missed-time.md) | CO₂, and readings from while you were away |
| [Mac](docs/mac-app.md), [iPhone and iPad](docs/ios-app.md), [Android](android/README.md) | The apps |
| [Collector and server](docs/collector-server.md) | Bluetooth on one host, everything else on another |
| [Privacy](docs/privacy.md) | What the apps do with your data: it stays on your device or your server |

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
