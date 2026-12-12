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
Use `--adapter hci0` to select an adapter, or `--no-thermometer-history` to
send live readings only. Clock writes are off by default. A deployment that
needs automatic clock writes sets `--sync-thermometer-clocks` on the radio
host. The one-time clock action in a local Apple app is independent.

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

- The collector polls at startup, after adapter recovery, when a sensor first
  appears or returns after at least two minutes, and on a timer. It reports
  availability and the model from the Bluetooth name. The server applies its
  recording policy and checks for gaps. The first job reads up to a day.
  Later jobs can read up to 28,800 minute slots. The radio performs one GATT
  read at a time and keeps scanning for other thermometers.
- The server persists each assignment and its attempt ID before answering. A
  ten-minute lease bounds the time before retry. The collector only starts a
  GATT read when the lease has enough time left for its 210-second execution
  budget. A newer attempt fences off older results. A result delayed in the
  outbox can still finish its attempt if the server has yet to supersede it.
- Recovered slots preserve the time of the request and their indexes, including
  empty slots. The server stores a checkpoint when the processed window covers
  the gap. A damaged or interrupted transfer leaves the gap open. The server
  also distinguishes empty and valid short replies from transfer failures.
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
| `POST /internal/collector/v1/jobs` | Adapter state, available sensors, and optional attempt progress. Returns an optional assignment and the next check interval. |
| `POST /internal/collector/v1/batches` | A UUID and either live readings or an attempt result with the job UUID, time of the request, and slots. A history result uses the attempt UUID as its message ID. Returns HTTP 200 after commit, with the number of inserted history rows. |

A reused message UUID with different bytes, a superseded attempt, or an
invalid payload receives a permanent rejection. The collector logs and counts
rejections, removes those messages from the outbox, and continues. Network
and server errors, including authorization/configuration failures, retain the
message for retry. The server rejects observations more than two minutes in
the future or older than the 48-hour retry horizon. Server receipts are kept
for at least 49 hours.

The spool is limited to 64 MiB of payloads and 48 hours of retention. It
reserves 1 MiB for a history result. When full, it keeps queued messages and
counts new observations it cannot queue. Filesystem failures and expiry are
reported as lost messages. Passive scanning keeps running. The collector
metrics listener reports `thermopro_collector_spool_messages`,
`thermopro_collector_spool_bytes`, `thermopro_collector_lost_total`, and
`thermopro_collector_rejected_total`. The app's chart shows server-reported
reading or waiting status. A chart without a status can still have gaps.
