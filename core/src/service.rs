//! The running service without the web server: it opens the history store,
//! starts the scanner, the air conditioner client and the sample loop, and
//! builds the answers of the API. The server binary serves these answers
//! over HTTP; the macOS app asks for them directly.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::{Context, bail};
use serde::Serialize;
use serde_json::Value;

use crate::aircon::Aircon;
use crate::config::Config;
use crate::ingestion::Ingestion;
use crate::live::{Live, now};
use crate::model::{Bucket, Reading};
use crate::remote;
use crate::scanner;
use crate::store::{self, Store};
use crate::view::{self, OutdoorAnswer};
use crate::weather::Weather;

/// The most points one history answer holds.
pub const MAX_POINTS: i64 = 2000;

/// How to start a service.
#[derive(Debug, Clone)]
pub struct Options {
    /// sqlite://PATH, postgres://..., duckdb://PATH, or "none" for no history.
    pub database_url: String,
    pub config: Config,
    /// Record only the sensors in the config.
    pub known_only: bool,
    /// "local", "external" for app-owned scanning, "none", or a metrics URL.
    pub scanner: String,
    pub adapters: scanner::Adapters,
    /// Skip automatic history reads from thermometers on the local radio.
    pub no_thermometer_history: bool,
    /// Allow the local scanner to set thermometer clocks on history reads.
    pub sync_thermometer_clocks: bool,
    /// The Temtop air monitors to ask, for the local scanner.
    pub temtop: crate::temtop::Options,
    pub aircon_url: Option<String>,
    /// Seconds between stored samples.
    pub interval: i64,
}

pub struct Service {
    pub live: Arc<Live>,
    pub store: Arc<Store>,
    pub ingestion: Arc<Ingestion>,
    pub config: Arc<Config>,
    pub aircon: Arc<Aircon>,
    pub weather: Arc<Weather>,
    pub interval: i64,
}

/// A request the service cannot answer, and why.
#[derive(Debug)]
pub enum Error {
    BadRequest(String),
    Internal(anyhow::Error),
}

impl From<anyhow::Error> for Error {
    fn from(e: anyhow::Error) -> Self {
        Error::Internal(e)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::BadRequest(m) => write!(f, "{m}"),
            Error::Internal(e) => write!(f, "{e:#}"),
        }
    }
}

#[derive(Serialize)]
pub struct LiveAnswer {
    pub scanning: bool,
    pub readings: Vec<Reading>,
    pub heard: Vec<Reading>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub thermometer_history: HashMap<String, crate::live::HistoryStatus>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub thermometer_history_supported: HashMap<String, bool>,
}

#[derive(Serialize)]
pub struct DiscoverAnswer {
    pub now: f64,
    pub scanning: bool,
    /// Whether this instance records only the sensors in its config file.
    pub known_only: bool,
    /// Every thermometer heard in the last ten minutes.
    pub sensors: Vec<Reading>,
}

#[derive(Serialize)]
pub struct SensorsAnswer {
    pub now: f64,
    pub scanning: bool,
    /// Seconds between stored samples.
    pub interval: i64,
    pub sensors: Vec<SensorEntry>,
}

#[derive(Serialize)]
pub struct SensorEntry {
    pub sensor: String,
    pub name: String,
    /// The latest reading heard since the start, or the newest stored one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<Reading>,
}

#[derive(Serialize)]
pub struct HistoryAnswer {
    pub sensor: String,
    pub from: i64,
    pub to: i64,
    pub step: i64,
    pub points: Vec<Bucket>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thermometer_history: Option<crate::live::HistoryStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_recovery: Option<crate::ingestion::HistoryRecovery>,
    /// `[temperature, humidity]` per point, smoothed for drawing the line.
    /// The points keep the averages for the numbers.
    pub smooth: Vec<[f64; 2]>,
}

#[derive(Serialize)]
pub struct TimelineAnswer {
    pub from: i64,
    pub to: i64,
    pub step: i64,
    /// Sensor -> one bucket per step that has data, oldest first.
    pub sensors: BTreeMap<String, Vec<Bucket>>,
    /// Sensor -> average humidity per bucket, aligned with `sensors`.
    pub humidity: BTreeMap<String, Vec<f64>>,
}

/// The longest timeline: twenty years.
pub const MAX_SPAN: i64 = 20 * 366 * 86_400;

/// The period of the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Seconds(i64),
    All,
}

impl Span {
    /// "all" or a number of seconds, as the page and the apps send it.
    pub fn parse(s: &str) -> Option<Span> {
        if s == "all" {
            Some(Span::All)
        } else {
            s.parse().ok().map(Span::Seconds)
        }
    }
}

/// The bucket size for a range: whole sample intervals, at most `MAX_POINTS`.
pub fn step_for(from: i64, to: i64, points: i64, interval: i64) -> i64 {
    let points = points.clamp(1, MAX_POINTS);
    let raw = ((to - from).max(1) + points - 1) / points;
    let intervals = (raw + interval - 1) / interval;
    intervals.max(1) * interval
}

/// The shortest span the history averages over on each side of a point.
pub const SMOOTH_SECONDS: i64 = 600;

/// The averages of `points`, `[temperature, humidity]`, smoothed with a
/// moving average over at least `SMOOTH_SECONDS` on each side, or two steps
/// on long ranges. The sensors report in tenths, so a reading that sits
/// between two tenths flips from one to the other, and short buckets draw
/// that as a saw. Gaps longer than the window stay gaps.
pub fn smooth(points: &[Bucket], step: i64) -> Vec<[f64; 2]> {
    let half = SMOOTH_SECONDS.max(2 * step);
    // Triangular weights that are still above zero at the window's edge.
    let reach = (half + step) as f64;
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let mut lo = 0;
    points
        .iter()
        .map(|b| {
            while points[lo].ts < b.ts - half {
                lo += 1;
            }
            let (mut w, mut t, mut h) = (0.0, 0.0, 0.0);
            for p in points[lo..].iter().take_while(|p| p.ts <= b.ts + half) {
                let k = 1.0 - (p.ts - b.ts).abs() as f64 / reach;
                w += k;
                t += k * p.temperature;
                h += k * p.humidity;
            }
            [round(t / w), round(h / w)]
        })
        .collect()
}

impl Service {
    /// A service over parts that already exist, with nothing started.
    pub fn new(
        live: Arc<Live>,
        store: Arc<Store>,
        config: Config,
        aircon: Arc<Aircon>,
        interval: i64,
    ) -> Arc<Self> {
        let ingestion = Ingestion::new(store.clone(), live.clone(), interval);
        Arc::new(Service {
            live,
            ingestion,
            store,
            weather: Weather::new(config.weather.clone()),
            config: Arc::new(config),
            aircon,
            interval,
        })
    }

    /// Opens the store and starts the scanner, the air conditioner client
    /// and the sample loop. Needs a Tokio runtime.
    pub async fn start(o: Options) -> anyhow::Result<Arc<Self>> {
        let names = o.config.names();
        let store_url = if o.database_url == "none" {
            "sqlite::memory:"
        } else {
            o.database_url.as_str()
        };
        let store = Arc::new(
            Store::open(store_url)
                .await
                .context("opening the database")?,
        );
        let rows: Vec<store::Sensor> = names
            .iter()
            .map(|(id, name)| store::Sensor {
                id: id.clone(),
                name: name.clone(),
            })
            .collect();
        store.put_sensors(&rows).await?;
        tracing::info!(
            "history in {}, {} named sensors",
            if o.database_url == "none" {
                "memory only"
            } else {
                store.kind()
            },
            names.len()
        );
        let live = Live::ignoring(names, o.known_only, o.config.ignored.clone());
        live.thermometer_clock_updates
            .send_replace(o.sync_thermometer_clocks);
        live.temtop.send_replace(o.temtop);
        let aircon = Aircon::new(o.aircon_url.clone());
        let svc = Service::new(live, store, o.config, aircon, o.interval);
        match o.scanner.as_str() {
            "local" => {
                let recovery = (o.database_url != "none" && !o.no_thermometer_history)
                    .then(|| svc.ingestion.clone());
                #[cfg(target_os = "macos")]
                if let Some(recovery) = &recovery {
                    recovery.enable_local_sync();
                }
                tokio::spawn(scanner::run(svc.live.clone(), o.adapters, recovery));
            }
            "external" | "none" => {}
            url if url.starts_with("http://") || url.starts_with("https://") => {
                tokio::spawn(remote::run(svc.live.clone(), url.to_string()));
            }
            other => bail!("--scanner must be local, external, none or a URL, not {other:?}"),
        }
        tokio::spawn(crate::aircon::run(svc.aircon.clone()));
        if o.database_url != "none" {
            tokio::spawn(sample_loop(svc.clone(), o.scanner != "none"));
        }
        Ok(svc)
    }

    /// The example flat with made-up readings, all in memory. `offset` is
    /// the local time's, in seconds east of UTC.
    pub async fn demo(offset: i64) -> anyhow::Result<Arc<Self>> {
        Self::demo_with_config(offset, crate::demo::config()?).await
    }

    /// Run the example readings on an edited example plan in memory.
    pub async fn demo_with_config(offset: i64, config: Config) -> anyhow::Result<Arc<Self>> {
        let store = Arc::new(Store::open("sqlite::memory:").await?);
        store
            .put_samples(&crate::demo::samples(now() as i64, offset))
            .await?;
        let live = Live::ignoring(config.names(), false, config.ignored.clone());
        tokio::spawn(crate::demo::run(live.clone(), offset));
        Ok(Service::new(live, store, config, Aircon::new(None), 60))
    }

    /// Stores the current readings now, not at the end of the interval: a
    /// phone may stop the app at any moment once it is in the background.
    pub async fn save(&self) -> anyhow::Result<()> {
        self.ingestion.save_local(now()).await
    }

    pub fn scanning(&self) -> bool {
        self.live.is_scanning()
    }

    pub fn live_answer(&self) -> LiveAnswer {
        LiveAnswer {
            scanning: self.scanning(),
            readings: self.live.readings(),
            heard: self.live.heard(now()),
            thermometer_history: self.live.all_history_statuses(),
            thermometer_history_supported: self.live.all_history_support(),
        }
    }

    /// For finding new sensors: every thermometer in range, recorded or not.
    pub fn discover(&self) -> DiscoverAnswer {
        let now = now();
        DiscoverAnswer {
            now,
            scanning: self.scanning(),
            known_only: self.live.known_only(),
            sensors: self.live.heard(now),
        }
    }

    /// Deletes a sensor's history and what was heard of it. One that still
    /// sends comes back as a new sensor.
    pub async fn forget(&self, sensor: &str) -> anyhow::Result<()> {
        self.ingestion.forget(sensor, now()).await
    }

    pub async fn sensors(&self) -> anyhow::Result<SensorsAnswer> {
        let mut names = self.live.names().clone();
        for s in self.store.sensors().await? {
            names.entry(s.id).or_insert(s.name);
        }
        let live = self.live.readings();
        let stored = self.store.latest().await?;
        let mut ids: Vec<String> = names.keys().cloned().collect();
        ids.extend(live.iter().map(|r| r.sensor.clone()));
        ids.extend(stored.iter().map(|s| s.sample.sensor.clone()));
        ids.sort();
        ids.dedup();
        // The store may have them from before they were ignored.
        ids.retain(|id| !self.live.ignores(id));
        let sensors = ids
            .into_iter()
            .map(|id| {
                let name = names.get(&id).cloned().unwrap_or_else(|| id.clone());
                let reading = live.iter().find(|r| r.sensor == id).cloned().or_else(|| {
                    stored
                        .iter()
                        .find(|s| s.sample.sensor == id)
                        .map(|s| Reading {
                            sensor: id.clone(),
                            name: name.clone(),
                            temperature: s.sample.temperature,
                            humidity: s.sample.humidity,
                            co2: s.sample.co2,
                            battery: s.sample.battery,
                            rssi: s.sample.rssi,
                            seen: s.seen,
                        })
                });
                SensorEntry {
                    sensor: id,
                    name,
                    reading,
                }
            })
            .collect();
        Ok(SensorsAnswer {
            now: now(),
            scanning: self.scanning(),
            interval: self.interval,
            sensors,
        })
    }

    /// One sensor's history. `from` defaults to a day before `to`, `to` to
    /// now, `points` to 500.
    pub async fn history(
        &self,
        sensor: &str,
        from: Option<i64>,
        to: Option<i64>,
        points: Option<i64>,
    ) -> Result<HistoryAnswer, Error> {
        let to = to.unwrap_or_else(|| now() as i64 + 1);
        let from = from.unwrap_or(to - 86_400);
        if from >= to {
            return Err(Error::BadRequest("from must be before to".into()));
        }
        // A range that starts before the first sample (such as "all") starts there.
        let from = match self.store.first_ts(sensor).await? {
            Some(first) if first > from && first < to => first,
            _ => from,
        };
        let step = step_for(from, to, points.unwrap_or(500), self.interval);
        let points = self.store.history(sensor, from, to, step).await?;
        Ok(HistoryAnswer {
            sensor: sensor.to_string(),
            from,
            to,
            step,
            smooth: smooth(&points, step),
            points,
            thermometer_history: self.live.history_status(sensor),
            history_recovery: None,
        })
    }

    /// Record the span shown by a chart, which can be smaller than its loaded
    /// data. A normal history request never asks the radio to do any work.
    pub async fn view_history(
        &self,
        view: &str,
        revision: u64,
        visible: (i64, i64),
        loaded: (i64, i64),
        answer: &mut HistoryAnswer,
    ) -> Result<(), Error> {
        let view = uuid::Uuid::parse_str(view)
            .map_err(|_| Error::BadRequest("invalid history view".into()))?;
        let now = now() as i64;
        // After a restart an air monitor may not have been read yet.
        let air_monitor = self.live.is_air_monitor(&answer.sensor)
            || answer.points.iter().any(|p| p.co2.is_some());
        let gaps = if air_monitor {
            Vec::new()
        } else {
            crate::history_view::visible_gaps(
                visible.0.max(loaded.0),
                visible.1.min(loaded.1),
                answer.step,
                self.interval,
                &answer.points,
                now,
            )
        };
        let count = gaps.len();
        self.ingestion.update_view(
            view,
            revision,
            (count > 0).then_some((answer.sensor.as_str(), gaps)),
            now,
        );
        if count == 0 {
            answer.thermometer_history = None;
        }
        if !air_monitor {
            answer.history_recovery = Some(
                self.ingestion
                    .history_recovery(&answer.sensor, count, now)
                    .await?,
            );
        }
        Ok(())
    }

    pub async fn retry_history(
        &self,
        view: &str,
        revision: u64,
        sensor: &str,
    ) -> Result<bool, Error> {
        let view = uuid::Uuid::parse_str(view)
            .map_err(|_| Error::BadRequest("invalid history view".into()))?;
        Ok(self
            .ingestion
            .retry_history(view, revision, sensor, now() as i64)
            .await?)
    }

    pub fn close_history_view(&self, view: &str, revision: u64) -> Result<(), Error> {
        let view = uuid::Uuid::parse_str(view)
            .map_err(|_| Error::BadRequest("invalid history view".into()))?;
        self.ingestion
            .update_view(view, revision, None, now() as i64);
        Ok(())
    }

    /// All sensors over the same buckets, for the time slider. `hours`
    /// defaults to 24 (at most 24 * 31), `points` to 96.
    /// All sensors over the same buckets, for the time slider: the last
    /// `span` seconds, or all the history with [`Span::All`].
    pub async fn timeline(
        &self,
        span: Span,
        points: Option<i64>,
    ) -> anyhow::Result<TimelineAnswer> {
        let points = points.unwrap_or(96).clamp(4, 500);
        let mut ids: Vec<String> = self.live.names().keys().cloned().collect();
        ids.extend(
            self.store
                .latest()
                .await?
                .into_iter()
                .map(|s| s.sample.sensor),
        );
        ids.sort();
        ids.dedup();
        // The store may have them from before they were ignored.
        ids.retain(|id| !self.live.ignores(id));
        let seconds = match span {
            Span::Seconds(s) => s.clamp(3600, MAX_SPAN),
            Span::All => {
                let mut first = None::<i64>;
                for id in &ids {
                    if let Some(t) = self.store.first_ts(id).await? {
                        first = Some(first.map_or(t, |f| f.min(t)));
                    }
                }
                first
                    .map_or(86_400, |f| now() as i64 - f)
                    .clamp(3600, MAX_SPAN)
            }
        };
        let step = step_for(0, seconds, points, self.interval);
        let to = (now() as i64 / step + 1) * step;
        let from = to - step * points;
        let mut sensors = BTreeMap::new();
        let mut humidity = BTreeMap::new();
        for id in ids {
            let b = self.store.history(&id, from, to, step).await?;
            humidity.insert(id.clone(), b.iter().map(|x| x.humidity).collect());
            sensors.insert(id, b);
        }
        Ok(TimelineAnswer {
            from,
            to,
            step,
            sensors,
            humidity,
        })
    }

    /// The forecast of the chosen weather service and what follows from it.
    /// Asks the service only when somebody looks.
    pub async fn outdoor(&self) -> Result<OutdoorAnswer, Error> {
        let weather = self.weather.answer();
        if !weather.enabled {
            return Ok(OutdoorAnswer::default());
        }
        let config = serde_json::to_value(&*self.config).and_then(serde_json::from_value);
        let sensors = serde_json::to_value(self.sensors().await?).and_then(serde_json::from_value);
        Ok(view::outdoor(&view::Input {
            config: config.map_err(anyhow::Error::from)?,
            sensors: sensors.map_err(anyhow::Error::from)?,
            weather: Some(weather),
            ..Default::default()
        }))
    }

    /// The air conditioners as the API lists them.
    pub fn ac(&self) -> Value {
        if !self.aircon.enabled() {
            return serde_json::json!({"enabled": false, "units": []});
        }
        let mut v = self
            .aircon
            .view()
            .unwrap_or_else(|| serde_json::json!({"connected": false, "units": []}));
        v["enabled"] = Value::Bool(true);
        v
    }
}

/// Writes one sample per heard sensor and per air conditioner at the end of
/// every interval.
async fn sample_loop(svc: Arc<Service>, local_readings: bool) {
    let interval = svc.interval;
    loop {
        let now = now();
        let next = (now as i64 / interval + 1) * interval;
        // Just before the boundary, so the sample carries this interval's time.
        let wait = (next as f64 - now - 0.5).max(0.0);
        tokio::time::sleep(Duration::from_secs_f64(wait)).await;
        let t = crate::live::now();
        if local_readings && let Err(e) = svc.ingestion.save_local(t).await {
            svc.live.write_errors.fetch_add(1, Ordering::Relaxed);
            tracing::error!("writing thermometer samples: {e:#}");
        }
        let ts = t as i64 - (t as i64).rem_euclid(interval);
        if let Err(e) = svc.store.put_ac_samples(&svc.aircon.samples(ts)).await {
            svc.live.write_errors.fetch_add(1, Ordering::Relaxed);
            tracing::error!("writing air conditioner samples: {e:#}");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps() {
        assert_eq!(step_for(0, 86_400, 500, 60), 180);
        assert_eq!(step_for(0, 600, 500, 60), 60);
        // A year at most MAX_POINTS points.
        let s = step_for(0, 365 * 86_400, 100_000, 60);
        assert!(365 * 86_400 / s <= MAX_POINTS);
        assert_eq!(s % 60, 0);
    }

    fn bucket(ts: i64, t: f64) -> Bucket {
        Bucket {
            ts,
            temperature: t,
            temperature_min: t,
            temperature_max: t,
            humidity: 50.0,
            co2: None,
        }
    }

    #[test]
    fn smooths_the_saw() {
        // A reading that flips between two tenths every minute.
        let p: Vec<Bucket> = (0..60)
            .map(|i| bucket(i * 60, if i % 2 == 0 { 21.1 } else { 21.2 }))
            .collect();
        let s = smooth(&p, 60);
        assert_eq!(s.len(), p.len());
        for v in &s[10..50] {
            assert!((v[0] - 21.15).abs() < 0.01, "{}", v[0]);
            assert_eq!(v[1], 50.0);
        }
        // The points keep the readings.
        assert_eq!(p[11].temperature, 21.2);
    }

    #[test]
    fn keeps_gaps_and_flat_lines() {
        // Two flat stretches an hour apart do not blend.
        let p: Vec<Bucket> = (0..10)
            .map(|i| bucket(i * 60, 20.0))
            .chain((70..80).map(|i| bucket(i * 60, 25.0)))
            .collect();
        let s = smooth(&p, 60);
        assert!(s[..10].iter().all(|v| v[0] == 20.0));
        assert!(s[10..].iter().all(|v| v[0] == 25.0));
        assert!(smooth(&[], 60).is_empty());
    }
}
