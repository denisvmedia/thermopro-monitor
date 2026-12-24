//! The recorded history as a CSV file, for a spreadsheet.

use std::io::Write;

use crate::memory::Clock;
use crate::service::Service;
use crate::view::{fmt, to_fahrenheit};

/// Rows read from the store at a time.
const PART: i64 = 5_000;

/// One cell, quoted when it has to be.
fn cell(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// A time of the device's zone in the form spreadsheets take for a date.
fn time(ts: i64) -> String {
    match Clock::local(ts) {
        Some(c) => format!(
            "20{:02}-{:02}-{:02} {:02}:{:02}",
            c.year, c.month, c.day, c.hour, c.minute
        ),
        None => ts.to_string(),
    }
}

/// Writes every stored reading, thermometer by thermometer, oldest first.
/// Returns how many there were.
pub async fn csv(service: &Service, out: &mut impl Write, fahrenheit: bool) -> anyhow::Result<u64> {
    let unit = if fahrenheit { "F" } else { "C" };
    // With the mark, Excel reads the names as UTF-8.
    write!(
        out,
        "\u{feff}Time,Thermometer,Name,Temperature ({unit}),Humidity (%),Battery (%),Signal (dBm),CO2 (ppm)\r\n"
    )?;
    let mut rows = 0;
    for s in service.sensors().await?.sensors {
        let who = format!("{},{}", cell(&s.sensor), cell(&s.name));
        let mut from = i64::MIN;
        loop {
            let part = service.store.samples(&s.sensor, from, PART).await?;
            let Some(last) = part.last() else { break };
            from = last.ts + 1;
            for r in &part {
                let t = if fahrenheit {
                    to_fahrenheit(r.temperature)
                } else {
                    r.temperature
                };
                let number = |v: Option<i64>| v.map(|v| v.to_string()).unwrap_or_default();
                write!(
                    out,
                    "{},{who},{},{},{},{},{}\r\n",
                    time(r.ts),
                    fmt(Some(t), 1),
                    fmt(Some(r.humidity), 0),
                    number(r.battery.map(i64::from)),
                    number(r.rssi.map(i64::from)),
                    number(r.co2.map(i64::from)),
                )?;
                rows += 1;
            }
        }
    }
    out.flush()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use super::*;
    use crate::aircon::Aircon;
    use crate::config::Config;
    use crate::live::Live;
    use crate::model::Sample;
    use crate::store::Store;

    #[tokio::test]
    async fn every_row_once() {
        let store = Arc::new(Store::open("sqlite::memory:").await.unwrap());
        let row = |sensor: &str, i: i64, rssi: Option<i16>| Sample {
            sensor: sensor.into(),
            ts: i * 60,
            temperature: -0.5,
            humidity: 48.0,
            co2: rssi.map(|_| 640),
            battery: rssi.map(|_| 100),
            rssi,
        };
        // More than one part, and one from a thermometer's memory.
        let many: Vec<_> = (0..PART + 10).map(|i| row("A1B2", i, Some(-70))).collect();
        store.put_samples(&many).await.unwrap();
        store.add_samples(&[row("C3D4", 1, None)]).await.unwrap();
        let names = BTreeMap::from([("A1B2".to_string(), "Hall, \"big\"".to_string())]);
        let service = Service::new(
            Live::new(names, false),
            store,
            Config::default(),
            Aircon::new(None),
            60,
        );
        let mut out = Vec::new();
        let n = csv(&service, &mut out, false).await.unwrap();
        assert_eq!(n, PART as u64 + 11);
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines.len() as u64, n + 2);
        assert!(
            lines[0].ends_with("Temperature (C),Humidity (%),Battery (%),Signal (dBm),CO2 (ppm)")
        );
        assert!(lines[1].ends_with(",A1B2,\"Hall, \"\"big\"\"\",-0.5,48,100,-70,640"));
        assert!(lines[n as usize].ends_with(",C3D4,C3D4,-0.5,48,,,"));

        let mut out = Vec::new();
        csv(&service, &mut out, true).await.unwrap();
        assert!(String::from_utf8(out).unwrap().contains(",31.1,48,"));
    }
}
