# Air monitors

HeatPlan reads CO₂, temperature and humidity from a Temtop C1+. It does not
send them in its advertisements like a thermometer does, so HeatPlan connects
to it for a few seconds every five minutes. Because of that, a monitor is read
only after you choose it. Its sensor ID is the last four digits of its serial
number.

- **Server or collector**: `--temtop 9012`, repeated or separated by commas
  for several monitors. The option belongs on the host with the Bluetooth
  adapter. A monitor in range that is not chosen is named once in the log.
- **Mac, iPhone and iPad**: **Air monitors** in Settings lists the ones in
  range. On a Mac it is in the **Thermometers** tab.
  The Android app shows CO₂ from a server and does not read monitors itself.
- Place the monitor in a room like any thermometer. If the room has several
  devices, the panel on the web page lets you choose between them.
- Below 1000 ppm the air counts as fresh, up to 2000 ppm as stuffy, and above
  that as bad.
- The monitor accepts one connection at a time. While the Temtop app is
  connected to it, HeatPlan cannot read it and tries again a minute later. If
  that fails too, the pauses get longer, up to four intervals: each attempt
  costs time in which the thermometers may not be heard.
- The monitor itself stores a record every half hour. HeatPlan takes these
  records at each read and fills the gaps with them, for example after the
  computer was off. The monitor gives out each record **only once**, so the
  Temtop app will not get the ones that HeatPlan took. To leave them to the
  app, set `--no-thermometer-history`; that also turns off the recovery of
  thermometer history.
- HeatPlan does not change the monitor's clock, which may be wrong. It compares
  it with its own at each read and corrects the times of the records.
- Some Bluetooth controllers cannot scan while they are connected. The
  thermometers are then not heard for the few seconds of each read. With the
  [recovery helper for a BCM4377](collector-server.md#how-delivery-and-recovery-work)
  the controller is also reset after each read, and the thermometers can be
  silent for about half a minute. Keep the interval at five minutes or more
  there: at one minute they could be silent almost half of the time.

Only the C1+ is supported. The protocol is described in
[temtop-cli](https://github.com/denisvmedia/temtop-cli/blob/main/docs/protocol.md).
