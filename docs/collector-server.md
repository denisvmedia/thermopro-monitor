# Collector and server

Use the split setup when the Linux host within Bluetooth range is separate
from the machine that runs the web service. The collector reads live
advertisements and runs history jobs. The server decides what to store, owns
the database and migrations, and serves the web and native apps. The same
binary can still run with `--scanner local` and a database on one host. The
macOS and iOS apps can still scan and store data on the device.

![The collector polls the server for jobs and uploads measurements from its local outbox. The server alone writes the main database and serves browser and native clients.](collector-server.png)

## Run both processes

Build or install the same release on both hosts. The collector needs Linux
with BlueZ and access to the host's system D-Bus socket. The example uses
loopback so you can run both processes on one Linux machine. Across hosts, set
the server listener to a private address and use an HTTPS endpoint for
`--collector-server`, with TLS terminated by a private proxy. Keep the
collector listener separate from the public app and metrics listeners.

Generate a random token (for example, with `openssl rand -hex 32`) and supply
the same `THERMOPRO_COLLECTOR_TOKEN` environment variable to both processes.
The server authorizes one collector identity per deployment. Run one server
instance against the main database, and one collector per identity and spool.
Keep the collector credential in your deployment's secret store.

Server command:

```sh
thermopro-monitor \
  --scanner none \
  --database-url sqlite://thermopro.db \
  --listen 127.0.0.1:8080 \
  --collector-listen 127.0.0.1:8081 \
  --collector-id home-radio
```

You can use the existing PostgreSQL or DuckDB database URL on the server
instead. Sensor names, `--known-only`, ignored devices, and the sample
interval are configured here. Keep the usual app URL for browsers and native
clients.

Collector command, from a writable directory on a persistent volume:

```sh
thermopro-monitor \
  --collector-server http://127.0.0.1:8081 \
  --collector-id home-radio \
  --collector-spool ./collector-outbox.db \
  --metrics-listen 127.0.0.1:9102
```

The outbox stores pending uploads. Keep the database and its SQLite WAL on
the persistent volume together. The collector needs no main database URL.
Use `--adapter hci0` to select an adapter, or
[several](../README.md#several-bluetooth-adapters). Use
`--no-thermometer-history` to send live readings only. Clock writes are off by
default. A deployment that needs automatic clock writes sets
`--sync-thermometer-clocks` on the radio host. The one-time clock action in a
local Apple app is independent.

A Temtop air monitor is chosen on the collector too, with `--temtop`. Update
the server first: an older one accepts the readings but drops their CO₂. The
collector takes the records that a monitor has stored only if the server says
that it can save them.

The [Compose example](../examples/collector-server.compose.yaml) runs the
two processes with separate volumes and only publishes the app port. Set
`THERMOPRO_IMAGE` to an image built from this version and provide the shared
token. Run `docker compose -f examples/collector-server.compose.yaml up -d`
on a Linux Bluetooth host, then open `http://127.0.0.1:8080`.

## Switch from legacy polling

1. Stop the old Bluetooth scanner. Back up the main database and keep the
   server's current configuration and sample interval.
2. Remove the old `THERMOPRO_SCANNER=http://…` from the server and configure
   `--scanner none` with `--collector-listen`, the identity, and the secret.
   A legacy poll writer and the private collector listener cannot be enabled
   together. Restart the server. It updates existing SQLite, PostgreSQL, or
   DuckDB databases on open. Existing readings, names, air conditioner
   history, and recovery checkpoints are retained. Earlier rows keep unknown
   provenance and are protected from device backfill.
3. On the radio host, remove `THERMOPRO_HISTORY_DATABASE_URL` and any main
   database credential, configure the collector command, and start it. The
   first poll reports adapter and sensor availability. Check live readings and
   the history chart at the existing app URL. Check the collector logs and
   outbox metrics if the graph shows gaps.

A server can still be started with `--scanner URL` and without the private
listener for legacy live polling. Legacy polling carries the most recent
readings and does not upload history. Deploy the collector and server from
the same release when switching modes.

## How delivery and recovery work

On Linux hosts where the BCM4377 controller needs recovery around a history read,
the collector can use `THERMOPRO_CONTROLLER_RECOVERY_SOCKET`. The example
`thermopro-bcm4377-recovery.socket` and matching service in `examples/` run
the reset on the host. Install the helper at
`/usr/local/libexec/thermopro-bcm4377-reset.py` and expose the socket directory
to the collector. The example grants access to the image's group, 65532.

The example requires one BCM4377 controller named `hci0` with a dedicated PCI
function that supports FLR. Set `THERMOPRO_ADAPTER=hci0` on the collector. It
resets before a leased connection, waits for fresh advertisements, and resets
again before resuming live discovery after the connection. Recently active
thermometers must be fresh before either the preparation or the history
connection starts. The oldest of those readings limits the duration of the
connection so the scanner can return to live discovery sooner.

A reset can fail: on a busy host `systemctl` may be slow, and an audio
session manager such as WirePlumber may start bluetoothd again over D-Bus
while the helper stops it. The helper then resets the controller anyway,
with bluetoothd running. If a reset still fails, the controller may hear
nothing after the connection, and no read comes to reset it. So when no
thermometer has been heard for 45 seconds after a failed reset, the collector
asks for a reset again.

The helper refuses to work with a second Bluetooth adapter in the host, because
the reset stops Bluetooth for both. It is not needed then: let the second one
make the connections with `--connect-adapter` and leave out
`THERMOPRO_CONTROLLER_RECOVERY_SOCKET`. The BCM4377 only listens.

- The foreground chart asks for recovery only for gaps in its visible range.
  Extra data requested for scrolling and other history API reads do not
  schedule Bluetooth connections. Closing, changing or hiding the chart
  releases its request. The server chooses recent visible gaps for a
  supported thermometer that the collector can hear.
- Thermometers send a sequence of recent minutes, starting with the
  newest. The server groups gaps within the last six hours of the same view
  into one read and saves only missing timestamps in those gaps. After a
  failed read, the next attempt starts with the newest gap. The chart
  refreshes as data arrives.
- The chart shows its visible gaps, the recovery phase, and the last result.
  **Sync history** prioritizes the selected thermometer and brings its retry
  forward. It uses the current chart range and the usual safeguards for
  live readings.
- If the collector waits for fresh advertisements until it can no longer
  start the read, the server records a deferral. It keeps the wider set of
  visible gaps eligible and reports the event in `thermopro_history_deferred_total`.
- The radio starts a history connection only after a period of stable
  live reception. It pauses discovery during the bounded connection to
  avoid radio stalls on controllers that cannot reliably scan and read at
  the same time. It resumes discovery immediately after the connection and
  waits for fresh live samples before another job. The collector also
  restarts discovery if previously heard thermometers all go silent.
- The server persists each assignment and its attempt ID before answering. A
  lease bounds the time before retry. The collector only starts a read when
  it can finish within the lease. A job that has yet to start is released
  when its gap is no longer visible or its thermometer is unavailable. A
  result delayed in the outbox can still finish its attempt if the server
  has yet to supersede it.
- Recovered slots preserve the time of the request and their indexes, including
  empty slots. A damaged or interrupted transfer leaves the gap open. The
  server also distinguishes empty and valid short replies from transfer
  failures.
- Live samples use their original observation time and keep it through
  retries. Within a bucket, newer live observations win and live samples
  replace recovered samples. History never marks a sensor newly heard.
- The collector persists the upload before attempting HTTP. The server commits
  the samples, receipt, and any recovery state in one transaction. Retry
  reuses identical bytes and the same UUID. An ACK confirms durable storage.
  Forgetting a sensor fences out older observations and invalidates pending
  history attempts for that sensor.

### Private HTTP API

Both endpoints require `Authorization: Bearer …` and
`X-Thermopro-Collector: …`. JSON bodies are limited to 1 MiB. The collector
reports at most 256 devices per poll. A complete 28,800-slot result fits in
one request.

| Operation | Request and reply |
| --- | --- |
| `POST /internal/collector/v1/jobs` | Adapter state, available sensors, and optional attempt progress. Returns an optional assignment, the next check interval, and whether the server accepts stored records of air monitors. |
| `POST /internal/collector/v1/batches` | A UUID and either live readings, stored records of an air monitor, or an attempt result with the job UUID, time of the request, and slots. A history result uses the attempt UUID as its message ID. Returns HTTP 200 after commit, with the number of inserted history rows. |

A reused message UUID with different bytes, a superseded attempt, or an
invalid payload receives a permanent rejection. The collector logs and counts
rejections, removes those messages from the outbox, and continues. Network
and server errors, including authorization/configuration failures, retain the
message for retry. The server rejects observations more than two minutes in
the future or older than the 48-hour retry horizon. Stored records of an air
monitor may be up to a year old. Server receipts are kept
for at least 49 hours.

The spool is limited to 64 MiB of payloads and 48 hours of retention. History
leaves 1 MiB of capacity for live samples. Live samples are sent first. When
full, the spool keeps queued messages and
counts new observations it cannot queue. Filesystem failures and expiry are
reported as lost messages. Passive scanning keeps running. The collector
metrics listener reports `thermopro_collector_spool_messages`,
`thermopro_collector_spool_bytes`, `thermopro_collector_lost_total`, and
`thermopro_collector_rejected_total`. The app's chart shows server-reported
reading or waiting status. A chart without a status can still have gaps.
