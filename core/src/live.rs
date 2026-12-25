//! The latest reading of each sensor, shared by the scanner, the sampler
//! and the web server.

use std::collections::{BTreeMap, BTreeSet, HashMap};
#[cfg(target_vendor = "apple")]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::frame::{self, Frame};
use crate::model::{Reading, Sample};

#[cfg(target_vendor = "apple")]
pub(crate) type ClockReply = tokio::sync::oneshot::Sender<anyhow::Result<()>>;

/// How long a thermometer stays in the discovery list after its last
/// advertisement.
pub const HEARD_FOR: f64 = 600.0;

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Default)]
pub struct Live {
    /// Short ID -> name, from the sensors file.
    names: BTreeMap<String, String>,
    /// Record only the sensors in the file.
    known_only: bool,
    /// Sensors to leave out everywhere, from the same file.
    ignored: BTreeSet<String>,
    latest: RwLock<HashMap<String, Reading>>,
    /// Every thermometer heard, recorded or not, for finding new sensors.
    /// Kept in memory only, for HEARD_FOR seconds.
    heard: RwLock<HashMap<String, Reading>>,
    counts: RwLock<HashMap<String, u64>>,
    pub scanning: AtomicBool,
    collector_report_at: AtomicU64,
    /// Asks the scanner to start its scan anew, after the app was away.
    pub rescan: tokio::sync::Notify,
    /// A restarted Apple scan should reconsider recovery as devices return.
    #[cfg(target_vendor = "apple")]
    pub(crate) history_rescan: tokio::sync::Notify,
    /// The app is in the background: thermometers are not connected to.
    pub away: tokio::sync::watch::Sender<bool>,
    /// The Temtop air monitors to ask for their readings, and how often.
    pub temtop: tokio::sync::watch::Sender<crate::temtop::Options>,
    /// When each air monitor in range was last heard, asked or not.
    air_monitors: RwLock<BTreeMap<String, f64>>,
    /// Whether an automatic history read may write the thermometer clock.
    pub thermometer_clock_updates: tokio::sync::watch::Sender<bool>,
    history_status: RwLock<HashMap<String, HistoryStatus>>,
    history_supported: RwLock<HashMap<String, bool>>,
    pub(crate) history_reads: AtomicU64,
    pub(crate) history_rows: AtomicU64,
    pub(crate) history_errors: AtomicU64,
    pub(crate) history_deferred: AtomicU64,
    #[cfg(target_vendor = "apple")]
    clock_requests: Mutex<HashMap<String, ClockReply>>,
    pub write_errors: AtomicU64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryStatus {
    Reading,
    Waiting,
}

/// Restores the previous state if the scanner is canceled or the read fails.
pub(crate) struct HistoryRead<'a> {
    live: &'a Live,
    sensor: &'a str,
    after: Option<HistoryStatus>,
}

impl HistoryRead<'_> {
    pub(crate) fn finished(&mut self, covered: bool) {
        self.after = (!covered).then_some(HistoryStatus::Waiting);
    }
}

impl Drop for HistoryRead<'_> {
    fn drop(&mut self) {
        let mut status = self.live.history_status.write().unwrap();
        if status.get(self.sensor) != Some(&HistoryStatus::Reading) {
            return;
        }
        if let Some(after) = self.after {
            status.insert(self.sensor.to_owned(), after);
        } else {
            status.remove(self.sensor);
        }
    }
}

impl Live {
    pub fn new(names: BTreeMap<String, String>, known_only: bool) -> Arc<Self> {
        Arc::new(Self {
            names,
            known_only,
            ..Default::default()
        })
    }

    pub fn ignoring(
        names: BTreeMap<String, String>,
        known_only: bool,
        ignored: BTreeSet<String>,
    ) -> Arc<Self> {
        Arc::new(Self {
            names,
            known_only,
            ignored,
            ..Default::default()
        })
    }

    /// Whether this instance keeps the history of a sensor.
    pub fn records(&self, sensor: &str) -> bool {
        !self.ignores(sensor) && (!self.known_only || self.names.contains_key(sensor))
    }

    pub fn ignores(&self, sensor: &str) -> bool {
        self.ignored.contains(sensor)
    }

    /// Drops what was heard of a sensor.
    pub fn forget(&self, sensor: &str) {
        self.latest.write().unwrap().remove(sensor);
        self.heard.write().unwrap().remove(sensor);
        self.counts.write().unwrap().remove(sensor);
        self.history_status.write().unwrap().remove(sensor);
        self.history_supported.write().unwrap().remove(sensor);
    }

    /// Remembers an air monitor in range. Returns whether it is one to ask.
    pub(crate) fn note_air_monitor(&self, id: &str, now: f64) -> bool {
        let wanted = self.temtop.borrow().wants(id) && !self.ignores(id);
        let mut heard = self.air_monitors.write().unwrap();
        if heard.insert(id.to_owned(), now).is_none() && !wanted {
            tracing::info!("air monitor {id} is in range; it is not one of the chosen ones");
        }
        wanted
    }

    /// The air monitors heard in the last HEARD_FOR seconds.
    pub fn air_monitors(&self, now: f64) -> Vec<String> {
        self.air_monitors
            .read()
            .unwrap()
            .iter()
            .filter(|(_, seen)| now - **seen < HEARD_FOR)
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub(crate) fn note_collector(&self, scanning: bool, at: i64) {
        self.scanning.store(scanning, Ordering::Relaxed);
        self.collector_report_at.store(at as u64, Ordering::Relaxed);
    }

    fn collector_report_is_fresh(&self) -> bool {
        let at = self.collector_report_at.load(Ordering::Relaxed);
        at == 0 || now() - (at as f64) < 60.0
    }

    pub fn is_scanning(&self) -> bool {
        self.scanning.load(Ordering::Relaxed) && self.collector_report_is_fresh()
    }

    pub fn history_status(&self, sensor: &str) -> Option<HistoryStatus> {
        if self.collector_report_is_fresh() {
            self.history_status.read().unwrap().get(sensor).copied()
        } else {
            None
        }
    }

    pub(crate) fn all_history_statuses(&self) -> HashMap<String, HistoryStatus> {
        if self.collector_report_is_fresh() {
            self.history_status.read().unwrap().clone()
        } else {
            HashMap::new()
        }
    }

    pub(crate) fn set_remote_history_statuses(&self, mut statuses: HashMap<String, HistoryStatus>) {
        statuses.retain(|sensor, _| self.records(sensor));
        *self.history_status.write().unwrap() = statuses;
    }

    pub(crate) fn clear_history_status(&self, sensor: &str) {
        self.history_status.write().unwrap().remove(sensor);
    }

    pub(crate) fn reading_history<'a>(&'a self, sensor: &'a str) -> HistoryRead<'a> {
        let after = self
            .history_status
            .write()
            .unwrap()
            .insert(sensor.to_owned(), HistoryStatus::Reading);
        HistoryRead {
            live: self,
            sensor,
            after,
        }
    }

    pub(crate) fn note_history_supported(&self, sensor: &str, supported: bool) {
        if self.ignores(sensor) {
            return;
        }
        let mut known = self.history_supported.write().unwrap();
        if known.get(sensor) != Some(&supported) {
            known.insert(sensor.to_owned(), supported);
        }
    }

    /// None if unknown, and for an air monitor: it is read every few minutes,
    /// so the time in between is no gap to recover.
    pub fn history_supported(&self, sensor: &str) -> Option<bool> {
        if self.is_air_monitor(sensor) {
            return None;
        }
        self.history_supported.read().unwrap().get(sensor).copied()
    }

    pub(crate) fn is_air_monitor(&self, sensor: &str) -> bool {
        let latest = self.latest.read().unwrap();
        latest.get(sensor).is_some_and(|r| r.co2.is_some())
    }

    pub(crate) fn last_seen(&self, sensor: &str) -> Option<f64> {
        self.latest
            .read()
            .unwrap()
            .get(sensor)
            .map(|reading| reading.seen)
    }

    pub(crate) fn all_history_support(&self) -> HashMap<String, bool> {
        let mut known = self.history_supported.read().unwrap().clone();
        known.retain(|sensor, _| !self.is_air_monitor(sensor));
        known
    }

    #[cfg(target_vendor = "apple")]
    pub fn can_set_clock_once(&self, sensor: &str) -> bool {
        !*self.thermometer_clock_updates.borrow()
            && self.records(sensor)
            && self.history_supported(sensor) == Some(true)
    }

    #[cfg(target_vendor = "apple")]
    pub async fn set_clock_once(&self, sensor: &str) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.can_set_clock_once(sensor),
            "The selected thermometer cannot be set manually right now."
        );
        let (send, receive) = tokio::sync::oneshot::channel();
        {
            let mut requests = self.clock_requests.lock().unwrap();
            requests.retain(|_, previous| !previous.is_closed());
            anyhow::ensure!(
                !requests.contains_key(sensor),
                "A clock update is already waiting for this thermometer."
            );
            requests.insert(sensor.to_owned(), send);
        }
        let result = tokio::time::timeout(std::time::Duration::from_secs(65), receive).await;
        self.clock_requests
            .lock()
            .unwrap()
            .retain(|_, pending| !pending.is_closed());
        result.map_err(|_| {
            anyhow::anyhow!("No clock update completed. Make sure the thermometer is in range.")
        })??
    }

    #[cfg(target_vendor = "apple")]
    pub(crate) fn take_clock_request(&self, sensor: &str) -> Option<ClockReply> {
        self.clock_requests.lock().unwrap().remove(sensor)
    }

    pub fn known_only(&self) -> bool {
        self.known_only
    }

    pub fn names(&self) -> &BTreeMap<String, String> {
        &self.names
    }

    /// Takes one decoded advertisement of any thermometer: remembers it for
    /// discovery, and records it when this instance records that sensor.
    pub fn hear(&self, address: &str, f: Frame, rssi: Option<i16>, seen: f64) {
        let sensor = frame::short_id(address);
        if self.ignores(&sensor) {
            return;
        }
        self.note_heard(Reading {
            name: sensor.clone(),
            sensor: sensor.clone(),
            temperature: f.temperature,
            humidity: f.humidity,
            co2: None,
            battery: f.battery,
            rssi,
            seen,
        });
        if !self.known_only || self.names.contains_key(&sensor) {
            self.record(address, f, rssi, seen);
        }
    }

    /// Takes a thermometer that another instance heard, recorded or not.
    pub fn note_heard(&self, mut r: Reading) {
        if self.ignores(&r.sensor) {
            return;
        }
        if let Some(name) = self.names.get(&r.sensor) {
            r.name = name.clone();
        }
        let mut heard = self.heard.write().unwrap();
        if heard.get(&r.sensor).is_some_and(|old| old.seen >= r.seen) {
            return;
        }
        heard.retain(|_, old| r.seen - old.seen < HEARD_FOR);
        heard.insert(r.sensor.clone(), r);
    }

    /// The thermometers heard in the last HEARD_FOR seconds, strongest
    /// signal first.
    pub fn heard(&self, now: f64) -> Vec<Reading> {
        let mut out: Vec<Reading> = self
            .heard
            .read()
            .unwrap()
            .values()
            .filter(|r| now - r.seen < HEARD_FOR)
            .cloned()
            .collect();
        out.sort_by(|a, b| b.rssi.cmp(&a.rssi).then(a.sensor.cmp(&b.sensor)));
        out
    }

    /// Takes one decoded advertisement.
    pub fn record(&self, address: &str, f: Frame, rssi: Option<i16>, seen: f64) {
        let sensor = frame::short_id(address);
        let name = self
            .names
            .get(&sensor)
            .cloned()
            .unwrap_or_else(|| sensor.clone());
        let reading = Reading {
            sensor: sensor.clone(),
            name,
            temperature: f.temperature,
            humidity: f.humidity,
            co2: None,
            battery: f.battery,
            rssi,
            seen,
        };
        self.latest.write().unwrap().insert(sensor.clone(), reading);
        *self.counts.write().unwrap().entry(sensor).or_default() += 1;
    }

    /// Takes a reading that another instance decoded. Older or repeated
    /// readings are ignored; the name comes from this instance's config.
    pub fn merge(&self, mut r: Reading) {
        if self.ignores(&r.sensor) {
            return;
        }
        self.note_heard(r.clone());
        if self.known_only && !self.names.contains_key(&r.sensor) {
            return;
        }
        if let Some(name) = self.names.get(&r.sensor) {
            r.name = name.clone();
        }
        let mut latest = self.latest.write().unwrap();
        if latest.get(&r.sensor).is_some_and(|old| old.seen >= r.seen) {
            return;
        }
        *self
            .counts
            .write()
            .unwrap()
            .entry(r.sensor.clone())
            .or_default() += 1;
        latest.insert(r.sensor.clone(), r);
    }

    pub fn readings(&self) -> Vec<Reading> {
        let mut out: Vec<Reading> = self.latest.read().unwrap().values().cloned().collect();
        out.sort_by(|a, b| a.sensor.cmp(&b.sensor));
        out
    }

    /// One sample per sensor heard in the last `interval` seconds, stamped
    /// with the start of the current interval.
    pub fn samples(&self, now: f64, interval: i64) -> Vec<Sample> {
        let ts = now as i64 - (now as i64).rem_euclid(interval);
        self.readings()
            .into_iter()
            .filter(|r| now - r.seen < interval as f64)
            .map(|r| Sample {
                sensor: r.sensor,
                ts,
                temperature: r.temperature,
                humidity: r.humidity,
                co2: r.co2,
                battery: r.battery,
                rssi: r.rssi,
            })
            .collect()
    }

    /// The Prometheus text format.
    pub fn metrics(&self) -> String {
        let readings = self.readings();
        let counts = self.counts.read().unwrap().clone();
        let mut out = String::new();
        let mut family = |name: &str, kind: &str, help: &str, rows: Vec<(String, f64)>| {
            if rows.is_empty() {
                return;
            }
            out += &format!("# HELP {name} {help}\n# TYPE {name} {kind}\n");
            for (labels, value) in rows {
                out += &format!("{name}{labels} {}\n", number(value));
            }
        };
        let labels = |r: &Reading| {
            format!(
                "{{sensor=\"{}\",name=\"{}\"}}",
                escape(&r.sensor),
                escape(&r.name)
            )
        };
        let per = |f: &dyn Fn(&Reading) -> Option<f64>| -> Vec<(String, f64)> {
            readings
                .iter()
                .filter_map(|r| f(r).map(|v| (labels(r), v)))
                .collect()
        };
        family(
            "thermopro_scanning",
            "gauge",
            "1 while the Bluetooth scanner or collector reports discovery.",
            vec![(String::new(), if self.is_scanning() { 1.0 } else { 0.0 })],
        );
        family(
            "thermopro_store_write_errors_total",
            "counter",
            "Failed writes of samples to the database.",
            vec![(
                String::new(),
                self.write_errors.load(Ordering::Relaxed) as f64,
            )],
        );
        for (name, help, counter) in [
            (
                "thermopro_history_reads_total",
                "Completed reads of thermometer memory.",
                &self.history_reads,
            ),
            (
                "thermopro_history_rows_added_total",
                "History rows inserted without replacing existing samples.",
                &self.history_rows,
            ),
            (
                "thermopro_history_read_errors_total",
                "Failed reads of thermometer memory.",
                &self.history_errors,
            ),
            (
                "thermopro_history_deferred_total",
                "History attempts deferred to keep live scanning active.",
                &self.history_deferred,
            ),
        ] {
            family(
                name,
                "counter",
                help,
                vec![(String::new(), counter.load(Ordering::Relaxed) as f64)],
            );
        }
        // Every sensor in the sensors file, heard or not: an alert can then
        // tell a silent sensor from one that was never configured.
        let configured: Vec<(String, f64)> = self
            .names
            .iter()
            .map(|(id, name)| {
                (
                    format!("{{sensor=\"{}\",name=\"{}\"}}", escape(id), escape(name)),
                    1.0,
                )
            })
            .collect();
        family(
            "thermopro_sensor_configured",
            "gauge",
            "1 for each sensor in the sensors file.",
            configured,
        );
        family(
            "thermopro_temperature_celsius",
            "gauge",
            "The temperature the sensor reports.",
            per(&|r| Some(r.temperature)),
        );
        family(
            "thermopro_humidity_percent",
            "gauge",
            "The relative humidity the sensor reports.",
            per(&|r| Some(r.humidity)),
        );
        family(
            "thermopro_co2_ppm",
            "gauge",
            "The carbon dioxide an air monitor reports.",
            per(&|r| r.co2.map(f64::from)),
        );
        family(
            "thermopro_battery_percent",
            "gauge",
            "The battery level; 1 is low.",
            per(&|r| r.battery.map(f64::from)),
        );
        family(
            "thermopro_rssi_dbm",
            "gauge",
            "The signal strength of the last advertisement.",
            per(&|r| r.rssi.map(f64::from)),
        );
        family(
            "thermopro_last_seen_timestamp_seconds",
            "gauge",
            "When the sensor's last advertisement arrived.",
            per(&|r| Some(r.seen)),
        );
        family(
            "thermopro_advertisements_total",
            "counter",
            "Advertisements decoded per sensor.",
            per(&|r| counts.get(&r.sensor).map(|c| *c as f64)),
        );
        out
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_support_distinguishes_unheard_unsupported_and_supported_sensors() {
        let live = Live::ignoring(BTreeMap::new(), false, BTreeSet::from(["AA22".into()]));
        assert_eq!(live.history_supported("A1B2"), None);
        live.note_history_supported("A1B2", false);
        live.note_history_supported("C3D4", true);
        live.note_history_supported("AA22", true);
        assert_eq!(live.history_supported("A1B2"), Some(false));
        assert_eq!(live.history_supported("C3D4"), Some(true));
        assert_eq!(live.history_supported("AA22"), None);
        live.forget("C3D4");
        assert_eq!(live.history_supported("C3D4"), None);
    }

    #[test]
    fn an_air_monitor_has_no_history_to_recover() {
        let live = Live::default();
        live.note_history_supported("9012", false);
        live.merge(Reading {
            sensor: "9012".into(),
            name: "9012".into(),
            temperature: 22.0,
            humidity: 44.0,
            co2: Some(640),
            battery: Some(75),
            rssi: Some(-60),
            seen: 0.0,
        });
        assert_eq!(live.history_supported("9012"), None);
        assert!(live.all_history_support().is_empty());
    }

    #[test]
    fn reports_history_until_the_older_read_finishes() {
        let live = Live::default();
        {
            let mut first_day = live.reading_history("A1B2");
            assert_eq!(live.history_status("A1B2"), Some(HistoryStatus::Reading));
            assert_eq!(live.history_status("C3D4"), None);
            first_day.finished(false);
        }
        assert_eq!(live.history_status("A1B2"), Some(HistoryStatus::Waiting));
        drop(live.reading_history("A1B2"));
        assert_eq!(live.history_status("A1B2"), Some(HistoryStatus::Waiting));
        live.reading_history("A1B2").finished(true);
        assert_eq!(live.history_status("A1B2"), None);
    }

    #[cfg(target_vendor = "apple")]
    #[tokio::test]
    async fn manual_clock_requests_are_one_shot_and_require_automatic_updates_off() {
        let live = Arc::new(Live::default());
        live.note_history_supported("A1B2", true);
        assert!(live.set_clock_once("C3D4").await.is_err());
        live.thermometer_clock_updates.send_replace(true);
        assert!(live.set_clock_once("A1B2").await.is_err());
        live.thermometer_clock_updates.send_replace(false);
        let request = tokio::spawn({
            let live = live.clone();
            async move { live.set_clock_once("A1B2").await }
        });
        let reply = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                if let Some(reply) = live.take_clock_request("A1B2") {
                    break reply;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(live.take_clock_request("A1B2").is_none());
        assert!(live.take_clock_request("C3D4").is_none());
        reply.send(Ok(())).unwrap();
        request.await.unwrap().unwrap();
        assert!(!*live.thermometer_clock_updates.borrow());
    }

    #[test]
    fn thermometer_clock_updates_are_disabled_by_default() {
        let live = Live::new(BTreeMap::new(), false);
        assert!(!*live.thermometer_clock_updates.borrow());
    }

    fn frame(t: f64) -> Frame {
        Frame {
            temperature: t,
            humidity: 76.0,
            battery: Some(100),
        }
    }

    #[test]
    fn known_only_and_names() {
        let live = Live::new(BTreeMap::from([("A1B2".into(), "Balcony".into())]), true);
        live.hear("02:00:00:00:A1:B2", frame(4.0), None, 1.0);
        live.hear("02:00:00:00:00:01", frame(20.0), None, 1.0);
        assert_eq!(live.readings().len(), 1);
        assert_eq!(live.readings()[0].name, "Balcony");
        let open = Live::new(BTreeMap::new(), false);
        open.hear("02:00:00:00:00:01", frame(20.0), None, 1.0);
        assert_eq!(open.readings()[0].name, "0001");
    }

    #[test]
    fn hear_lists_sensors_that_are_not_recorded() {
        let live = Live::new(BTreeMap::from([("A1B2".into(), "Balcony".into())]), true);
        live.hear("02:00:00:00:A1:B2", frame(4.0), Some(-80), 100.0);
        live.hear("02:00:00:00:C3:D4", frame(21.0), Some(-60), 100.0);
        // Only the known sensor is recorded ...
        assert_eq!(live.readings().len(), 1);
        // ... but both are heard, the stronger first, with config names.
        let heard = live.heard(101.0);
        assert_eq!(
            heard.iter().map(|r| r.sensor.as_str()).collect::<Vec<_>>(),
            ["C3D4", "A1B2"]
        );
        assert_eq!(heard[1].name, "Balcony");
        // An older advertisement does not replace a newer one, and old
        // ones drop out of the list.
        live.hear("02:00:00:00:C3:D4", frame(30.0), Some(-60), 50.0);
        assert_eq!(live.heard(101.0)[0].temperature, 21.0);
        assert!(live.heard(100.0 + HEARD_FOR + 1.0).is_empty());
    }

    #[test]
    fn merge_keeps_the_newest() {
        let live = Live::new(BTreeMap::from([("A1B2".into(), "Balcony".into())]), true);
        let r = |seen: f64, t: f64| Reading {
            sensor: "A1B2".into(),
            name: "x".into(),
            temperature: t,
            humidity: 50.0,
            co2: None,
            battery: None,
            rssi: None,
            seen,
        };
        live.merge(r(10.0, 1.0));
        live.merge(r(5.0, 2.0));
        live.merge(Reading {
            sensor: "FFFF".into(),
            ..r(20.0, 3.0)
        });
        let all = live.readings();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].temperature, 1.0);
        assert_eq!(all[0].name, "Balcony");
    }

    #[test]
    fn samples_skip_silent_sensors() {
        let live = Live::new(BTreeMap::from([("A1B2".into(), "Balcony".into())]), false);
        live.record("02:00:00:00:A1:B2", frame(2.8), Some(-70), 1000.0);
        live.record("02:00:00:00:C3:D4", frame(21.0), Some(-60), 1075.0);
        let s = live.samples(1090.0, 60);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].sensor, "C3D4");
        assert_eq!(s[0].ts, 1080);
    }

    #[test]
    fn metrics_text() {
        let live = Live::new(BTreeMap::from([("A1B2".into(), "Bal\"cony".into())]), false);
        live.scanning.store(true, Ordering::Relaxed);
        live.record("02:00:00:00:A1:B2", frame(2.8), Some(-70), 1765290000.5);
        live.record("02:00:00:00:A1:B2", frame(2.8), Some(-70), 1765290000.5);
        let m = live.metrics();
        for line in [
            "thermopro_scanning 1\n",
            "thermopro_store_write_errors_total 0\n",
            "thermopro_temperature_celsius{sensor=\"A1B2\",name=\"Bal\\\"cony\"} 2.8\n",
            "thermopro_humidity_percent{sensor=\"A1B2\",name=\"Bal\\\"cony\"} 76\n",
            "thermopro_rssi_dbm{sensor=\"A1B2\",name=\"Bal\\\"cony\"} -70\n",
            "thermopro_last_seen_timestamp_seconds{sensor=\"A1B2\",name=\"Bal\\\"cony\"} 1765290000.5\n",
            "thermopro_advertisements_total{sensor=\"A1B2\",name=\"Bal\\\"cony\"} 2\n",
            "# TYPE thermopro_advertisements_total counter\n",
            "thermopro_sensor_configured{sensor=\"A1B2\",name=\"Bal\\\"cony\"} 1\n",
        ] {
            assert!(m.contains(line), "missing {line:?} in\n{m}");
        }
    }

    #[test]
    fn an_ignored_sensor_is_nowhere() {
        let live = Live::ignoring(BTreeMap::new(), false, BTreeSet::from(["A1B2".to_string()]));
        let f = Frame {
            temperature: 21.0,
            humidity: 50.0,
            battery: None,
        };
        live.hear("A1B2", f, None, 100.0);
        live.hear("C3D4", f, None, 100.0);
        assert_eq!(live.readings().len(), 1);
        assert_eq!(live.heard(100.0).len(), 1);
        live.merge(Reading {
            sensor: "A1B2".into(),
            ..live.readings()[0].clone()
        });
        assert_eq!(live.readings().len(), 1);
        live.forget("C3D4");
        assert!(live.readings().is_empty() && live.heard(100.0).is_empty());
    }
}
