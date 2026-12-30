# The server

The server is one program, `thermopro-monitor`. [Run it](../README.md#run-it) with Docker, or build it.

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
  for recovery jobs through the [private collector API](collector-server.md).

## Name the sensors and draw your home

**The easiest way: ask an AI.** Give ChatGPT, Claude or another assistant a
picture or a description of your floor plan with one of the tested prompts
in [prompts/](../prompts/), and it writes the whole config file. A coding agent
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

[Draw your floor plan](floor-plan.md) walks through it step by step and
describes every field, if you prefer to write the plan by hand.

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
| `--recovery-adapter` | the only `--connect-adapter` | Collector only: the adapter that the controller recovery socket resets, when several connect |
| `--temtop` | | The last four digits of a Temtop C1+'s serial number, see [Air monitors](air-monitors.md) |
| `--temtop-interval` | `300` | Seconds between two readings of an air monitor, 60 to 480 |
| `--aircon-url` | | The air conditioner service, see below |
| `--control` | `open` | Who may change the air conditioners: `open`, `header` or `off` |
| `--user-header` | `X-Forwarded-User` | With `--control header`: the header your authenticating proxy sets |

Every option can also be set as an environment variable: `THERMOPRO_` plus
the name in capitals, such as `THERMOPRO_DATABASE_URL`.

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
  [BCM4377](collector-server.md#how-delivery-and-recovery-work), let only
  the other one connect. Then no controller reset is needed. If some devices
  are in reach of the deaf one only, let both connect and name it with
  `--recovery-adapter`.

macOS gives programs one Bluetooth radio, whatever is plugged in, so the Mac
app cannot do this. Connect it to a server on Linux instead.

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
