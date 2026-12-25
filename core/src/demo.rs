//! The example flat with made-up readings, for a look at the app without
//! any thermometers. Nothing of it is kept on disk.
//!
//! It is a winter day: outside 0 degrees before dawn and 7 in the
//! afternoon. The living room warms with the sun around noon and is heated
//! in the evening, which dries the air. Dinner at 19:00 warms the kitchen
//! and makes it damp. The bedroom window is open from 22:30 to 23:00
//! before sleep. `macos/scripts/demo/model.py` is the same day for the
//! screenshots of the Mac app.

use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::config::Config;
use crate::frame::Frame;
use crate::live::{Live, now};
use crate::model::Sample;

/// The sensors of the example flat, with their signal and battery.
const SENSORS: [(&str, i16, u8); 4] = [
    ("A1B2", -62, 100),
    ("C3D4", -79, 1),
    ("9C0D", -70, 100),
    ("E5F6", -77, 50),
];

/// Seconds between two made-up samples, and how far back they go.
const STEP: i64 = 300;
const SPAN: i64 = 30 * 86_400;

/// The config of the example flat, without its air conditioner: an app on
/// its own has none.
pub fn config() -> anyhow::Result<Config> {
    let mut v: serde_json::Value =
        serde_json::from_str(include_str!("../../examples/config.json"))?;
    if let Some(c) = v.as_object_mut() {
        c.remove("air_conditioners");
    }
    Config::parse(&v.to_string())
}

fn bump(h: f64, center: f64, width: f64) -> f64 {
    let d = (h - center).abs();
    (-(d.min(24.0 - d) / width).powi(2)).exp()
}

/// 1 between `start` and `end`, with soft edges.
fn window(h: f64, start: f64, end: f64, ramp: f64) -> f64 {
    let up = 1.0 / (1.0 + (-(h - start) / (ramp / 4.0)).exp());
    let down = 1.0 / (1.0 + ((h - end) / (ramp / 4.0)).exp());
    up * down
}

/// The temperature and the humidity at a Unix time. `offset` is the local
/// time's, in seconds east of UTC.
fn value(sensor: &str, ts: f64, offset: i64) -> (f64, f64) {
    let local = ts + offset as f64;
    let h = local.rem_euclid(86_400.0) / 3600.0;
    // No two days are the same: some are a little warmer.
    let day = (local / 86_400.0).floor();
    let drift = 0.5 * (day * 1.7).sin() + 0.3 * (day * 0.6).cos();
    let evening = window(h, 17.0, 23.0, 1.5);
    let (t, rh) = match sensor {
        "E5F6" => {
            let t = 3.5 - 3.5 * ((h - 3.0) / 12.0 * PI).cos();
            (t + 3.0 * drift, 88.0 - t / 7.0 * 24.0)
        }
        "A1B2" => (
            20.2 + bump(h, 13.0, 2.5) + 3.0 * evening + drift,
            50.0 - 11.0 * evening + 6.0 * bump(h, 19.3, 0.8),
        ),
        "9C0D" => (
            20.5 + 0.6 * bump(h, 13.0, 2.5)
                + 3.2 * bump(h, 19.2, 0.9)
                + 1.5 * bump(h, 8.0, 0.6)
                + 1.2 * evening
                + drift,
            46.0 + 22.0 * bump(h, 19.2, 0.8) + 10.0 * bump(h, 8.0, 0.5),
        ),
        _ => {
            let open = window(h, 22.5, 23.0, 0.3);
            let cool = if !(2.0..23.0).contains(&h) {
                (1.0 - (h - 23.0).rem_euclid(24.0) / 3.0).max(0.0)
            } else {
                0.0
            };
            (
                20.6 + 0.6 * bump(h, 15.0, 3.0) - 3.4 * open - 2.0 * cool * (1.0 - open) + drift,
                47.0 + 14.0 * open + 6.0 * cool,
            )
        }
    };
    ((t * 10.0).round() / 10.0, rh.round())
}

/// The samples before `now`.
pub fn samples(now: i64, offset: i64) -> Vec<Sample> {
    let last = now - now.rem_euclid(STEP);
    SENSORS
        .iter()
        .flat_map(|&(sensor, rssi, battery)| {
            (0..SPAN / STEP).map(move |i| {
                let ts = last - i * STEP;
                let (temperature, humidity) = value(sensor, ts as f64, offset);
                Sample {
                    sensor: sensor.into(),
                    ts,
                    temperature,
                    humidity,
                    co2: None,
                    battery: Some(battery),
                    rssi: Some(rssi),
                }
            })
        })
        .collect()
}

/// Plays the thermometers: each is heard every few seconds.
pub async fn run(live: Arc<Live>, offset: i64) {
    live.scanning.store(true, Ordering::Relaxed);
    loop {
        let t = now();
        for (sensor, rssi, battery) in SENSORS {
            let (temperature, humidity) = value(sensor, t, offset);
            let f = Frame {
                temperature,
                humidity,
                battery: Some(battery),
            };
            live.hear(sensor, f, Some(rssi), t);
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_has_a_plan_and_no_air_conditioners() {
        let c = serde_json::to_value(config().unwrap()).unwrap();
        assert_eq!(c["plan"]["rooms"].as_array().unwrap().len(), 5);
        assert!(
            c.get("air_conditioners")
                .is_none_or(|a| a.as_object().is_none_or(|a| a.is_empty()))
        );
    }

    #[test]
    fn samples_are_plausible_and_on_the_grid() {
        let s = samples(1_750_000_123, 7200);
        assert_eq!(s.len(), SENSORS.len() * (SPAN / STEP) as usize);
        assert!(s.iter().all(|x| x.ts % STEP == 0 && x.ts <= 1_750_000_123));
        assert!(s.iter().all(|x| (-5.0..30.0).contains(&x.temperature)));
        assert!(s.iter().all(|x| (30.0..=100.0).contains(&x.humidity)));
    }
}
