# Missed time

HeatPlan can recover missed readings from a TP358S and supports the TP357S on
a best-effort basis. These models store up to 20 days of minute readings.

- HeatPlan tries to fill gaps larger than five minutes. It leaves thermometer
  clocks alone by default.
- Some firmware requires a clock update before sharing stored readings.
  Enable **Set thermometer clocks** in Settings to use the local time of
  your Mac, iPhone, or iPad for those reads. On iPhone and iPad, the switch
  is in **History**. Live readings are recorded with either setting.
- The most recent day comes first. The thermometer must stay in range during
  the read. If it does not answer, the app tries again later. Readings the app
  heard live are kept.
- On the Mac or iPhone, **Set thermometer clock** under the selected
  thermometer's chart sends a one-time update while **Set thermometer
  clocks** is off. It leaves the global setting off.
- The Linux or macOS server reads history on the host that owns the Bluetooth
  adapter. Set `--no-thermometer-history` (or `THERMOPRO_NO_THERMOMETER_HISTORY=true`)
  to disable it, or enable clock writes with `--sync-thermometer-clocks`
  (or `THERMOPRO_SYNC_THERMOMETER_CLOCKS=true`) if a sensor needs them.
- For a separate Linux Bluetooth host, use the [collector/server setup](collector-server.md).
  The collector prioritizes live readings and recovers gaps in the range shown
  by the web chart. It sends readings and recovered history through the server's
  private API. The server plans recovery and owns the main database.
