# Qualify thermometer history

HeatPlan can recover missed readings from a TP358S. The TP357S uses the same
protocol and is supported on a best-effort basis pending a hardware check.
HeatPlan tries to read history without setting the clock. Enable **Set
thermometer clocks** in Settings if the thermometer needs the handshake. The
switch starts off. Live advertisements and their recorded history work with
either setting.

## Run the macOS probe

Run these commands from the repository root. Start by listing advertisements,
then use the four-character ID shown on one of your thermometers. Service
discovery connects briefly and lists GATT services and characteristics without
writing to them.

```sh
cargo run -p thermopro-core --example probe_history -- list
cargo run -p thermopro-core --example probe_history -- inspect YOUR_ID
```

For a signal survey, collect 90 seconds of advertisements. To measure delivery
with a link open, hold a GATT discovery connection for the same interval.

```sh
cargo run -p thermopro-core --example probe_history -- list 90
cargo run -p thermopro-core --example probe_history -- inspect YOUR_ID 90
```

For a TP357S or TP358S, ask for the last two hours or request all 28,800
minute slots with the clock setting left off.

```sh
cargo run -p thermopro-core --example probe_history -- read YOUR_ID 120
cargo run -p thermopro-core --example probe_history -- read YOUR_ID 28800
```

Pass `--set-clock` for a separate attempt if you want to set the thermometer
to the Mac's local time.

Capture live advertisements and take a history reading immediately afterward to
compare their timing. Use the last live frame in each wall-clock minute, then
compare it to the estimated history minute and adjacent minutes. The history
response provides record order and a one-minute step. The probe estimates
timestamps from the Mac's time at the request.

```sh
cargo run -p thermopro-core --example probe_history -- observe YOUR_ID 480 > live.csv
cargo run -p thermopro-core --example probe_history -- read YOUR_ID 120 > history.txt
```

For a controlled interruption, disconnect after the first two history packets.
The first command reports the interruption. The second starts a fresh read.

```sh
cargo run -p thermopro-core --example probe_history -- read YOUR_ID 28800 --interrupt-after 2
cargo run -p thermopro-core --example probe_history -- read YOUR_ID 120
```

For an original TP357, the `legacy` command accepts `day`, `week`, or
`year`. It only sends the matching history request.

```sh
cargo run -p thermopro-core --example probe_history -- legacy YOUR_ID day
```

Keep the inventory and the full capture local. An export for a test fixture
contains only history notification bytes. For the official-app test, open the
same sensor's chart in [TempPro Sensor](https://apps.apple.com/cz/app/temppro-sensor/id1542573749)
on another device. Use the chart's refresh button during a Mac GATT hold, then
repeat the refreshes while the Mac runs several short reads. Record the app's
loading status and whether each Mac read completes. All advertisement counts
refer to events delivered by CoreBluetooth during the named window.

## Evidence and support

The availability survey on macOS observed three known units, all TP358S.
The history requests in this session used the clock-free mode.

| Model | Protocol and resolution | Support decision |
| --- | --- | --- |
| TP358S | The tested units answered the `0xcccc` request with minute records. | Use the Apple history recovery path with the clock setting off by default. Keep retry backoff for weak links. |
| TP357S | The documented protocol uses the same minute stream and includes a clock handshake. | Best-effort support pending a physical TP357S test. |
| TP357 | The documented legacy commands request a day at one-minute intervals or a week or year at one-hour intervals. | Keep the legacy commands in the diagnostic probe until a physical TP357 answers. |

### TP358S measurements

| Check | Observation |
| --- | --- |
| Read-only discovery | GATT discovery found the `…2b10` notification and `…2b11` command characteristics. |
| Short and full requests | The two-hour request returned 120 records in 0.66 s. A request for 28,800 returned 22,096 stored minute records in 12.09 s, about 15.3 days of retained slots. Connection setup took 6.15 and 1.48 s respectively. |
| Record timing | The short and full requests were 18 s apart in the same Mac wall minute. On a common window of 117 estimates, 75 temperature/humidity pairs matched at the same minute. All 117 matched after moving the full response's estimated labels one minute forward. |
| Live comparison | On a second unit, an eight-minute observation yielded 226 live frames in nine wall minutes. Across eight minutes common to the tested shifts from −2 to +2 minutes, all eight humidity pairs matched at zero shift and the temperature differences were within 0.2 °C. Several shifts fit this low-variation series similarly, leaving the absolute offset unresolved. |
| Advertisements while connected | The target delivered 56 events in the passive 90 s scan. With its GATT connection held open for 90 s, CoreBluetooth delivered zero target events and 40 events from other thermometers. Other thermometers also delivered two events during the full read. |
| Weak link | The weakest surveyed unit delivered 33 events in 90 s at a last reported −88 dBm. It completed two short reads, with signal reports of −86 and −89 dBm, connection waits of 31.41 and 30.90 s, and transfer times of 4.78 and 0.86 s. Both reads returned 120 records. |
| Interrupted transfer | A central-initiated disconnect after two history packets left the decoder with zero records. A new connection returned all 120 requested records in 0.66 s. |
| Concurrent use with the official app | TempPro Sensor displayed `Loading` during a Mac GATT hold and reported `Loading success` for that refresh. In a separate series on the same sensor, both iPhone refreshes reported success and all three Mac reads returned 120 records each. The two apps completed their requests in the same test window. The exact timing of the phone's Bluetooth link and transfers remains unmeasured. |

The [complete capture](../core/tests/fixtures/tp358s-no-clock.hex) and the
[interrupted capture](../core/tests/fixtures/tp358s-interrupted.hex) contain only
history notification bytes. The header carries the payload length, followed by
temperature/humidity data, with addresses, IDs, request echoes, and host
timestamps excluded. Core tests check successful decoding and rejection of the
interrupted frame.

Existing hardware work is tracked in [PR #53](https://github.com/denisvmedia/thermopro-monitor/pull/53)
and [issue #37](https://github.com/denisvmedia/thermopro-monitor/issues/37).
The request framing follows the
[TP357S protocol notes](https://github.com/giovannipizzi/pytp357s/blob/main/PROTOCOL.md)
and the [TP357 client](https://github.com/pasky/tp357).
