# thermopro-monitor

Reads ThermoPro Bluetooth thermometers (TP357, TP358, TP359, TP393 and
similar), keeps their history forever, and shows it on a floor plan of your
home: a heat map of temperature or humidity, a 24-hour time slider, and a
panel per room with charts back to the first reading. It can also show and
control air conditioners through a small companion service.

The thermometers send their readings in Bluetooth advertisements, so nothing
connects to them and their batteries last as long as without this program.

![The page on a laptop: a heat map of the flat, the selected room's readings and chart, and an air conditioner's controls](docs/screenshots/desktop.png)

| On a phone | Humidity | Edit layout |
|---|---|---|
| <img src="docs/screenshots/phone.png" alt="The page on a phone, one column" width="240"> | <img src="docs/screenshots/humidity.png" alt="The humidity layer, with a sensor that reports a low battery" width="420"> | <img src="docs/screenshots/edit-layout.png" alt="Edit layout: drag sensors and air conditioners, then copy the config" width="420"> |

A made-up day, replayed with the slider: the sun warms the living room at
noon, the air conditioner heats it in the evening and dries the air,
dinner makes the kitchen warm and damp, and the bedroom window is open for
half an hour before sleep.

![The map replaying 24 hours of temperature, then of humidity](docs/screenshots/day.gif)

The screenshots show `examples/config.json` with made-up readings.

## How it works

- One binary. It talks to BlueZ over the system D-Bus, so it needs Linux
  with `bluetoothd`. It does not need root: the default D-Bus policy lets any
  user start a discovery.
- History goes to SQLite, PostgreSQL or DuckDB, one row per sensor and
  minute (about 525,000 rows a year per sensor).
- The page, a JSON API and Prometheus metrics come from the same process.
- The scanner and the server can be split: run one instance next to the
  Bluetooth adapter with `--database-url none`, and point the main one at it
  with `--scanner http://scanner-host:9102`.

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

Give a JSON file with `--config`. The smallest one only names the sensors:

```json
{ "sensors": { "A1B2": { "name": "Living room" }, "C3D4": { "name": "Balcony" } } }
```

With a `plan` the page draws your rooms instead of tiles. See
[examples/config.json](examples/config.json). Rooms are polygons in any
coordinate system you like; `view_box` says which part to show. A room with
`"outside": true` (a balcony) is colored only by its own sensor and counts as
outside.

You do not have to measure where each sensor sits. Open the page, press
**Edit layout**, drag the sensors and air conditioners where they are, and
press **Copy config**: you get the whole file with the positions filled in.

[docs/floor-plan.md](docs/floor-plan.md) walks through drawing a plan step by step.

## Options

| Option | Default | Meaning |
|---|---|---|
| `--database-url` | `sqlite://thermopro.db` | `sqlite://PATH`, `postgres://...`, `duckdb://PATH` (build with `--features duckdb`), or `none` |
| `--config` | | The JSON file above |
| `--known-only` | off | Record only the sensors in the config file |
| `--scanner` | `local` | `local`, `none`, or the URL of another instance's metrics port |
| `--listen` | `0.0.0.0:8080` | The page and the API |
| `--metrics-listen` | | A second address for `/metrics`, `/healthz` and `/api/live` only |
| `--interval` | `60` | Seconds between stored samples |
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
`thermopro_battery_percent` (1, 50 or 100), `thermopro_rssi_dbm`,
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

Linux builds need `libdbus-1-dev` and `pkg-config`. On other systems the
program builds and serves stored data, without scanning.

## Credits

The frame format follows [thermopro-ble](https://github.com/Bluetooth-Devices/thermopro-ble)
and bleparser (both MIT).

## License

MIT
