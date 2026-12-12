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

For a TP357S or TP358S, ask for the last two hours without a clock write.
Repeat with `--set-clock` only if you want to set the thermometer to the Mac’s
local time. A full-size request is 28,800 minute records.

```sh
cargo run -p thermopro-core --example probe_history -- read YOUR_ID 120
cargo run -p thermopro-core --example probe_history -- read YOUR_ID 120 --set-clock
cargo run -p thermopro-core --example probe_history -- read YOUR_ID 28800 --set-clock
```

For an original TP357, the `legacy` command accepts `day`, `week`, or
`year`. It only sends the matching history request.

```sh
cargo run -p thermopro-core --example probe_history -- legacy YOUR_ID day
```

Keep a temporary copy of the `raw` lines for each confirmed result. Data
requests print the model and signal level without a device address or sensor
ID. Review raw records and timestamps before sharing a capture. Compare the
probe’s estimated minute timestamps with a contemporaneous export of live
readings. Repeat near and far from the Mac, and note the behavior with the
official app connected or when the link drops. Advertisement counts apply
only to the transfer window and to events CoreBluetooth delivers.

## Evidence and support

| Model | Protocol and resolution | Evidence and remaining checks |
| --- | --- | --- |
| TP358S | The `0xcccc` request works without a clock write on the tested unit. One record per minute, with up to 28,800 requested. | A short read returned 120 records in 0.71 s. A full-size request returned 21,684 stored records in 7.72 s. All 120 overlapping temperature and humidity records agreed. A third read matched the live advertisement received 11 seconds before the request at the estimated minute, with 0.0 °C and 0 humidity percentage points of difference. |
| TP357S | Same clock handshake and minute stream, documented by the protocol author. | Best-effort support. Hardware verification is pending. |
| TP357 | Separate day, week, and year commands. Day samples are one minute apart. Week and year samples are one hour apart. | Diagnostic only. Hardware verification is pending. |
| Other models | Live advertisements. | The probe can inspect GATT services. History support is unverified. |

The tested TP358S connected at −52 to −53 dBm in 1.33 to 4.06 seconds.
During the 7.72-second transfer, CoreBluetooth delivered two advertisements
from other thermometers and zero from the target. Weak-signal transfer
reliability, interrupted transfers, concurrent use of the official app, and
behavior immediately after a battery change still need a controlled test.

The [120-record capture](../core/tests/fixtures/tp358s-no-clock.hex) contains
only history notification bytes. The capture has no addresses, IDs, live
notifications, or host timestamps. A core test checks the framing, checksum,
and decoded record count.

Existing hardware work is tracked in [PR #53](https://github.com/denisvmedia/thermopro-monitor/pull/53)
and [issue #37](https://github.com/denisvmedia/thermopro-monitor/issues/37).
The request framing follows the
[TP357S protocol notes](https://github.com/giovannipizzi/pytp357s/blob/main/PROTOCOL.md)
and the [TP357 client](https://github.com/pasky/tp357).
