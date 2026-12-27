//! The Rust core of thermopro-monitor for the native apps, through UniFFI.
//!
//! An app asks a [`Monitor`] for the scene of what the person chose, as
//! JSON, and draws it with its own toolkit. The scene is the one the parity
//! tests compare with the web page (see parity/README.md), so every app
//! shows what the page shows. A monitor either runs the service itself
//! (scanning over Bluetooth and keeping history on this computer) or reads
//! another instance's API.
//!
//! The calls block: an app makes them off its main thread.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::Value;
use thermopro_core::config::{Config, WeatherPlace};
use thermopro_core::service::{Options, Service, Span};
use thermopro_core::view::{
    self, AcAnswer, ConfigAnswer, Input, SensorsAnswer, TimelineAnswer, ViewIn,
};
use thermopro_core::weather::{self, Weather, WeatherAnswer};

mod plan_editor;
pub use plan_editor::PlanEditor;

#[cfg(target_os = "android")]
mod android;

uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Error)]
pub enum MonitorError {
    Failed { reason: String },
}

impl std::fmt::Display for MonitorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let MonitorError::Failed { reason } = self;
        f.write_str(reason)
    }
}

impl std::error::Error for MonitorError {}

fn failed(e: impl std::fmt::Display) -> MonitorError {
    MonitorError::Failed {
        reason: format!("{e:#}"),
    }
}

enum Source {
    Local(Arc<Service>),
    Server {
        base: String,
        client: reqwest::Client,
        controls: reqwest::Client,
        /// The service that this device asks itself, see `set_weather`.
        weather: Arc<Weather>,
    },
}

struct CachedTimeline {
    span: String,
    fetched_at: Instant,
    answer: TimelineAnswer,
}

#[derive(uniffi::Object)]
pub struct Monitor {
    rt: tokio::runtime::Runtime,
    source: Source,
    app_scanner: bool,
    /// The cookies of a sign-in to the server (see `set_session`), sent
    /// with every request.
    session: Mutex<Option<String>>,
    timeline_cache: tokio::sync::Mutex<Option<CachedTimeline>>,
}

#[derive(uniffi::Record)]
pub struct HistoryView {
    pub id: String,
    pub revision: u64,
    pub from: i64,
    pub to: i64,
}

fn runtime() -> Result<tokio::runtime::Runtime, MonitorError> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(failed)
}

/// What the app passes besides the view the scene shares with the page.
#[derive(serde::Deserialize, Default)]
struct Extra {
    /// The chart's range in seconds, or "all"; the page's `range`.
    #[serde(default)]
    range: Option<String>,
    /// The timeline's period in seconds, or "all"; default a day.
    #[serde(default)]
    span: Option<String>,
    /// False leaves the chart out: the app loads its own with `chart`.
    #[serde(default)]
    chart: Option<bool>,
    /// Shows at most this many thermometers. The scene then has
    /// `thermometers` with all of them, see [`Listed`].
    #[serde(default)]
    limit: Option<usize>,
    /// The thermometers the person chose to show under the limit. Without
    /// any, those on the plan go first.
    #[serde(default)]
    chosen: Vec<String>,
    /// Include controls and current access alongside the floor plan's AC marks.
    #[serde(default)]
    ac_controls: bool,
}

/// A thermometer with readings, and whether a limit leaves it in the scene.
#[derive(serde::Serialize, Debug, PartialEq)]
struct Listed {
    id: String,
    name: String,
    shown: bool,
}

/// Takes the thermometers over the limit out of what a scene is built from.
/// The chosen ones stay, or, without a choice, those on the plan and then the
/// others. The history of all is still recorded.
fn keep(input: &mut Input, config: &Value, limit: usize, chosen: &[String]) -> Vec<Listed> {
    let room = |id: &str| config["sensors"][id]["room"].as_str();
    let mut all: Vec<Listed> = input
        .sensors
        .sensors
        .iter()
        .filter(|s| s.reading.is_some())
        .map(|s| {
            let of_room = room(&s.sensor).and_then(|r| {
                let rooms = config["plan"]["rooms"].as_array()?;
                rooms.iter().find(|x| x["id"] == r)?["name"].as_str()
            });
            Listed {
                id: s.sensor.clone(),
                name: of_room
                    .or(s.name.as_deref())
                    .unwrap_or(&s.sensor)
                    .to_string(),
                shown: false,
            }
        })
        .collect();
    all.sort_by_key(|s| (room(&s.id).is_none(), s.id.clone()));
    let picked = all.iter().any(|s| chosen.contains(&s.id));
    for s in all
        .iter_mut()
        .filter(|s| !picked || chosen.contains(&s.id))
        .take(limit)
    {
        s.shown = true;
    }
    let hidden = |id: &str| all.iter().any(|s| s.id == id && !s.shown);
    input.sensors.sensors.retain(|s| !hidden(&s.sensor));
    if let Some(t) = &mut input.timeline {
        t.sensors.retain(|id, _| !hidden(id));
    }
    all
}

#[uniffi::export]
impl Monitor {
    /// Runs the service on this computer: scans for the thermometers over
    /// Bluetooth and keeps their history in a SQLite file. Without a config
    /// file every heard sensor gets a square of its own.
    #[uniffi::constructor]
    pub fn local(
        config_path: Option<String>,
        database_path: String,
    ) -> Result<Arc<Self>, MonitorError> {
        Self::start_local(config_path, database_path, false)
    }

    /// The same local history and scenes, with passive BLE advertisements
    /// delivered by the application's platform scanner.
    #[uniffi::constructor]
    pub fn local_with_app_scanner(
        config_path: Option<String>,
        database_path: String,
    ) -> Result<Arc<Self>, MonitorError> {
        Self::start_local(config_path, database_path, true)
    }

    /// Updates the discovery status when the OS starts or stops the scan.
    pub fn set_app_scanning(&self, scanning: bool) {
        if let Some(svc) = self.app_scanner_service() {
            svc.live
                .scanning
                .store(scanning, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Receives manufacturer data from one advertisement at its reception time.
    /// The platform supplies an epoch timestamp in milliseconds and the signed
    /// RSSI in dBm. Pairing and connections are outside this interface.
    pub fn receive_advertisement(
        &self,
        name: String,
        address: String,
        manufacturer: u16,
        data: Vec<u8>,
        rssi: i16,
        received_ms: i64,
    ) -> bool {
        let Some(svc) = self.app_scanner_service() else {
            return false;
        };
        let seen = received_ms as f64 / 1000.0;
        let age = thermopro_core::live::now() - seen;
        if !svc.scanning() || !(-2.0..svc.interval as f64).contains(&age) {
            return false;
        }
        let Some((sensor, frame)) =
            thermopro_core::frame::decode_advertisement(&name, &address, manufacturer, &data)
        else {
            return false;
        };
        svc.live.merge(thermopro_core::model::Reading {
            name: sensor.clone(),
            sensor,
            temperature: frame.temperature,
            humidity: frame.humidity,
            co2: None,
            battery: frame.battery,
            rssi: Some(rssi),
            seen,
        });
        true
    }

    /// The example flat with made-up readings, to look at the app without
    /// thermometers. It keeps nothing on the device. `utc_offset` is the
    /// local time's, in seconds.
    #[uniffi::constructor]
    pub fn demo(utc_offset: i64) -> Result<Arc<Self>, MonitorError> {
        Self::start_demo(utc_offset, thermopro_core::demo::config().map_err(failed)?)
    }

    /// Apply a plan to the in-memory example without changing the saved plan.
    #[uniffi::constructor]
    pub fn demo_with_plan(utc_offset: i64, json: String) -> Result<Arc<Self>, MonitorError> {
        Self::start_demo(utc_offset, Config::parse(&json).map_err(failed)?)
    }

    /// Copy the native service's local config for editing.
    pub fn local_plan_config(&self) -> Result<String, MonitorError> {
        match &self.source {
            Source::Local(svc) => serde_json::to_string(&*svc.config).map_err(failed),
            Source::Server { .. } => Err(failed("Edit this plan on its server.")),
        }
    }
    /// Allows the local scanner to set thermometer clocks for history recovery.
    pub fn set_thermometer_clock_updates(&self, enabled: bool) {
        if let Source::Local(svc) = &self.source {
            svc.live.thermometer_clock_updates.send_replace(enabled);
        }
    }

    /// The IDs of the Temtop air monitors in range of the local scanner.
    pub fn air_monitors(&self) -> Vec<String> {
        match &self.source {
            Source::Local(svc) => svc.live.air_monitors(thermopro_core::live::now()),
            Source::Server { .. } => Vec::new(),
        }
    }

    /// Chooses the air monitors that the local scanner connects to for their
    /// readings, every five minutes.
    pub fn set_air_monitors(&self, ids: Vec<String>) -> Result<(), MonitorError> {
        let options = thermopro_core::temtop::Options::new(&ids, Duration::from_secs(300));
        if let Source::Local(svc) = &self.source {
            svc.live.temtop.send_replace(options.map_err(failed)?);
        }
        Ok(())
    }

    /// The weather service that the person chose, and the coordinates of home
    /// as they wrote them. An empty address turns the weather off. With a
    /// server this device asks the service, and an empty address leaves the
    /// weather that the server has.
    pub fn set_weather(&self, url: String, home: String) -> Result<(), MonitorError> {
        let place = match url.trim() {
            "" => None,
            _ => Some(weather_place(&url, &home)?),
        };
        match &self.source {
            Source::Local(svc) => svc.weather.set(place),
            Source::Server { weather, .. } => weather.set(place),
        }
        Ok(())
    }

    /// Progress of a local history read and whether the selected sensor can
    /// receive an explicit clock update.
    pub fn thermometer_status(&self, sensor: String) -> String {
        match &self.source {
            Source::Local(svc) => {
                #[cfg(target_vendor = "apple")]
                let can_set_clock = svc.live.can_set_clock_once(&sensor);
                #[cfg(not(target_vendor = "apple"))]
                let can_set_clock = false;
                serde_json::json!({
                    "history": svc.live.history_status(&sensor),
                    "historySupported": svc.live.history_supported(&sensor),
                    "canSetClock": can_set_clock,
                })
                .to_string()
            }
            Source::Server { .. } => self
                .rt
                .block_on(self.get("/api/live"))
                .map(|live| {
                    serde_json::json!({
                        "history": live["thermometer_history"][&sensor],
                        "historySupported": live["thermometer_history_supported"][&sensor],
                        "canSetClock": false
                    })
                    .to_string()
                })
                .unwrap_or_else(|_| "{}".into()),
        }
    }

    /// Sends one clock update to the selected local thermometer.
    pub fn set_thermometer_clock(&self, sensor: String) -> Result<(), MonitorError> {
        #[cfg(target_vendor = "apple")]
        if let Source::Local(svc) = &self.source {
            return self
                .rt
                .block_on(svc.live.set_clock_once(&sensor))
                .map_err(failed);
        }
        let _ = sensor;
        Err(failed(
            "A manual clock update requires this device's own Bluetooth scanner.",
        ))
    }

    /// The app goes to the background, where a phone may stop it at any
    /// moment: what was heard in the current minute is stored now.
    pub fn pause(&self) -> Result<(), MonitorError> {
        match &self.source {
            Source::Local(svc) => {
                self.set_app_scanning(false);
                svc.live.away.send_replace(true);
                self.rt.block_on(svc.save()).map_err(failed)
            }
            Source::Server { .. } => Ok(()),
        }
    }

    /// The app is in front again: the scan starts anew.
    pub fn resume(&self) {
        if let Source::Local(svc) = &self.source {
            svc.live.away.send_replace(false);
            svc.live.rescan.notify_one();
        }
    }

    /// The scene, as JSON, for a view as JSON: `layer`, `idx`, `sel`,
    /// `layout`, `heat_cols` (as in parity/README.md), `range`, `span` and
    /// `chart`.
    pub fn scene(&self, view_json: String) -> Result<String, MonitorError> {
        let raw: Value = serde_json::from_str(&view_json).map_err(failed)?;
        let view: ViewIn = serde_json::from_value(raw.clone()).map_err(failed)?;
        let extra: Extra = serde_json::from_value(raw).unwrap_or_default();
        let (scene, all, controls) = self.rt.block_on(self.build(view, extra))?;
        if all.is_none() && controls.is_none() {
            return serde_json::to_string(&scene).map_err(failed);
        }
        let mut scene = serde_json::to_value(&scene).map_err(failed)?;
        if let Some(all) = all {
            scene["thermometers"] = serde_json::to_value(&all).map_err(failed)?;
        }
        if let Some(controls) = controls {
            scene["ac_controls"] = controls;
        }
        serde_json::to_string(&scene).map_err(failed)
    }

    /// Writes the whole history on this device to a CSV file, with the
    /// temperatures in the person's degrees. Returns the number of rows.
    pub fn export_csv(&self, path: String, fahrenheit: bool) -> Result<u64, MonitorError> {
        match &self.source {
            Source::Local(svc) => {
                let file = std::fs::File::create(path).map_err(failed)?;
                let mut out = std::io::BufWriter::new(file);
                self.rt
                    .block_on(thermopro_core::export::csv(svc, &mut out, fahrenheit))
                    .map_err(failed)
            }
            Source::Server { .. } => Err(failed("only this device's history can be exported")),
        }
    }

    /// Deletes a thermometer's history on this computer. One that still
    /// sends comes back as new; to keep it out, put it under `ignored` in
    /// the config. A server's history is not this app's to delete.
    pub fn forget_sensor(&self, sensor: String) -> Result<(), MonitorError> {
        match &self.source {
            Source::Local(svc) => self.rt.block_on(async {
                let mut cache = self.timeline_cache.lock().await;
                svc.forget(&sensor).await.map_err(failed)?;
                *cache = None;
                Ok(())
            }),
            Source::Server { .. } => Err(failed("only this computer's history can be deleted")),
        }
    }

    /// A sensor's chart between two Unix times in at most `points` steps,
    /// as JSON (`view::ChartData`), or `null` without readings.
    pub fn chart(
        &self,
        sensor: String,
        from: i64,
        to: i64,
        points: i64,
    ) -> Result<String, MonitorError> {
        let history = self
            .rt
            .block_on(self.history(&sensor, from, to, points, None))?;
        let data: view::HistoryAnswer = self::from(history)?;
        serde_json::to_string(&view::chart_data(&data)).map_err(failed)
    }

    /// Loads the chart and registers the part visible on screen for history sync.
    pub fn chart_in_view(
        &self,
        sensor: String,
        from: i64,
        to: i64,
        points: i64,
        view: HistoryView,
    ) -> Result<String, MonitorError> {
        let mut history = self
            .rt
            .block_on(self.history(&sensor, from, to, points, Some(&view)))?;
        let recovery = history["history_recovery"].take();
        let data: view::HistoryAnswer = self::from(history)?;
        Ok(
            serde_json::json!({ "chart": view::chart_data(&data), "recovery": recovery })
                .to_string(),
        )
    }

    /// Requests an earlier retry for the sensor and revision shown by the chart.
    pub fn sync_history(
        &self,
        sensor: String,
        view: String,
        revision: u64,
    ) -> Result<bool, MonitorError> {
        self.rt.block_on(async {
            match &self.source {
                Source::Local(svc) => svc.retry_history(&view, revision, &sensor).await.map_err(failed),
                Source::Server { base, client, .. } => {
                    let res = self.with_session(client.post(format!("{base}/api/history/retry")))
                        .header("origin", origin_of(base))
                        .json(&serde_json::json!({ "view": view, "revision": revision, "sensor": sensor }))
                        .send().await.map_err(failed)?;
                    match res.status().as_u16() {
                        204 => Ok(true),
                        409 => Ok(false),
                        status => Err(failed(format!("The server could not request history sync ({status})."))),
                    }
                }
            }
        })
    }

    /// Withdraws an open chart when it is hidden or the source changes.
    pub fn close_history_view(&self, view: String, revision: u64) {
        match &self.source {
            Source::Local(svc) => {
                let _ = svc.close_history_view(&view, revision);
            }
            Source::Server { base, client, .. } => {
                let _ = self.rt.block_on(async {
                    self.with_session(client.get(format!(
                        "{base}/api/history/view?view={}&revision={revision}",
                        encode_segment(&view)
                    )))
                    .send()
                    .await
                });
            }
        }
    }

    /// The JSON answer to a GET of one of the service's API paths, such as
    /// `/api/discover` or `/api/history?sensor=A1B2&from=0&to=10`. The
    /// app's plan editor lists the thermometers it hears with it.
    pub fn answer(&self, path: String) -> Result<String, MonitorError> {
        let v = self.rt.block_on(async {
            match (&self.source, path.split('?').next().unwrap_or(&path)) {
                (Source::Local(svc), "/api/history") => {
                    let q = |k: &str| query(&path, k);
                    let sensor = q("sensor").ok_or_else(|| failed("no sensor"))?;
                    let num = |k: &str| q(k).and_then(|v| v.parse::<i64>().ok());
                    serde_json::to_value(
                        svc.history(&sensor, num("from"), num("to"), num("points"))
                            .await
                            .map_err(failed)?,
                    )
                    .map_err(failed)
                }
                _ => self.get(&path).await,
            }
        })?;
        serde_json::to_string(&v).map_err(failed)
    }
}

#[uniffi::export]
impl Monitor {
    /// Reads another thermopro-monitor's API, such as http://climate:8080.
    #[uniffi::constructor]
    pub fn server(url: String) -> Result<Arc<Self>, MonitorError> {
        let base = server_address(&url)?;
        let client = server_client(Duration::from_secs(15))?;
        let controls = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(failed)?;
        Ok(Arc::new(Monitor {
            rt: runtime()?,
            source: Source::Server {
                base,
                client,
                controls,
                weather: Weather::new(None),
            },
            app_scanner: false,
            session: Mutex::new(None),
            timeline_cache: tokio::sync::Mutex::new(None),
        }))
    }

    /// The air conditioners as the API gives them (`enabled`, `connected`,
    /// `units`), with the config's `control` (`open`, `sign-in` or `off`)
    /// and, with sign-in, the server's `sign_in` page as a full address and
    /// whether this monitor's session is `signed_in`. Without an air
    /// conditioner service, `enabled` is false.
    pub fn air_conditioners(&self) -> Result<String, MonitorError> {
        self.rt.block_on(async {
            let ac = self.get("/api/ac").await?;
            let config = self.get("/api/config").await?;
            let ac = self.with_ac_controls(ac, &config).await;
            serde_json::to_string(&ac).map_err(failed)
        })
    }

    /// Sets the cookies of a sign-in to the server, as one Cookie header
    /// value, or clears them. The app signs in on the server's own page (a
    /// proxy such as oauth2-proxy in front of it) and passes the cookies it
    /// got, so the proxy lets this monitor's changes through.
    pub fn set_session(&self, cookies: Option<String>) {
        *self.session.lock().unwrap() = cookies.filter(|c| !c.is_empty());
    }

    /// Sends a change to an air conditioner, as JSON with any of `status`
    /// (ON or OFF), `temperature`, `mode` and `fan_mode`. The server keeps
    /// it as pending until the unit confirms it.
    pub fn change_air_conditioner(
        &self,
        name: String,
        command_json: String,
    ) -> Result<(), MonitorError> {
        let Source::Server { base, controls, .. } = &self.source else {
            return Err(failed("this computer has no air conditioner service"));
        };
        // The server takes a change only from its own origin, as a guard
        // against other sites in a browser. This app is the server's own
        // client, so it names the server as its origin.
        let origin = origin_of(base);
        self.rt.block_on(async {
            let res = self
                .with_session(controls.post(format!("{base}/api/ac/{}", encode_segment(&name))))
                .header("content-type", "application/json")
                .header("origin", origin)
                .body(command_json)
                .send()
                .await
                .map_err(failed)?;
            if res.status().is_success() {
                return Ok(());
            }
            let status = res.status();
            if status.is_redirection() || status.as_u16() == 401 {
                return Err(failed("Sign in to change the air conditioners."));
            }
            let body: Value = res.json().await.unwrap_or_default();
            Err(failed(
                body.get("error")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("the change failed ({status})")),
            ))
        })
    }
}

fn weather_place(url: &str, home: &str) -> Result<WeatherPlace, MonitorError> {
    let (latitude, longitude) = weather::coordinates(home)
        .ok_or_else(|| failed("Write the coordinates of your home as 59.91, 10.75."))?;
    let place = WeatherPlace {
        url: url.trim().into(),
        latitude,
        longitude,
    };
    place.check().map_err(failed)?;
    Ok(place)
}

/// What the person confirms by adding the address of a weather service. The
/// apps show it before they keep the address.
#[uniffi::export]
pub fn weather_notice(url: String) -> String {
    weather::notice(&url)
}

/// Asks a weather service once, before the app keeps its address. Gives the
/// credit of its data; the error is a sentence for the person.
#[uniffi::export]
pub fn check_weather(url: String, home: String) -> Result<String, MonitorError> {
    let place = weather_place(&url, &home)?;
    let forecast = runtime()?
        .block_on(weather::check(&place))
        .map_err(failed)?;
    Ok(forecast.credit.text)
}

/// The picture of a girl and a boy dressed for the weather, a WebP file. The
/// scene has its name.
#[uniffi::export]
pub fn figure_picture(name: String) -> Option<Vec<u8>> {
    thermopro_core::figures::picture(&name).map(<[u8]>::to_vec)
}

/// What a checked server has, see [`check_server`].
#[derive(Debug, uniffi::Record)]
pub struct ServerInfo {
    /// The address to keep: without spaces and a slash at the end.
    pub url: String,
    pub title: Option<String>,
    pub thermometers: u32,
    /// The number of air conditioners, or none when the server has no air
    /// conditioner service.
    pub air_conditioners: Option<u32>,
}

/// Checks an address before the app keeps it: a thermopro-monitor must
/// answer there, with everything the app builds its scenes from. The error
/// is a sentence for the person who typed the address.
#[uniffi::export]
pub fn check_server(url: String) -> Result<ServerInfo, MonitorError> {
    let base = server_address(&url)?;
    let client = server_client(Duration::from_secs(8))?;
    runtime()?.block_on(async {
        let config: ConfigAnswer = checked(&client, &base, "/api/config").await?;
        let sensors: SensorsAnswer = checked(&client, &base, "/api/sensors").await?;
        let timeline: TimelineAnswer =
            checked(&client, &base, "/api/timeline?range=86400&points=96").await?;
        let ac: AcAnswer = checked(&client, &base, "/api/ac").await?;
        let plan_ok = config.plan.as_ref().is_none_or(|p| {
            p.view_box[2] > 0.0 && p.view_box[3] > 0.0 && p.rooms.iter().all(|r| r.points.len() > 2)
        });
        let time_ok = timeline.step > 0.0 && timeline.to > timeline.from;
        // A thermopro-monitor always says who may change things and when it
        // answered: an empty JSON object is something else.
        if config.control.is_none() || sensors.now <= 0.0 || !plan_ok || !time_ok {
            return Err(failed(NOT_OURS));
        }
        Ok(ServerInfo {
            url: base,
            title: config.title,
            thermometers: sensors.sensors.len() as u32,
            air_conditioners: ac.enabled.then_some(ac.units.len() as u32),
        })
    })
}

fn server_client(timeout: Duration) -> Result<reqwest::Client, MonitorError> {
    let builder = reqwest::Client::builder().timeout(timeout);
    #[cfg(target_os = "android")]
    let builder = builder.redirect(reqwest::redirect::Policy::custom(|redirect| {
        // Only a server explicitly configured with HTTP may use cleartext.
        // Never follow a redirect from HTTPS or to another cleartext origin.
        if redirect.url().scheme() == "http"
            && redirect
                .previous()
                .iter()
                .any(|url| url.origin() != redirect.url().origin())
        {
            return redirect.error("Server redirect would use an unapproved HTTP origin");
        }
        reqwest::redirect::Policy::default().redirect(redirect)
    }));
    builder.build().map_err(failed)
}

const NOT_OURS: &str =
    "Something answers at this address, but it is not a thermopro-monitor server.";

/// One of a server's answers, for [`check_server`].
async fn checked<T: DeserializeOwned>(
    client: &reqwest::Client,
    base: &str,
    path: &str,
) -> Result<T, MonitorError> {
    let res = client
        .get(format!("{base}{path}"))
        .send()
        .await
        .map_err(|e| {
            failed(if e.is_timeout() {
                "The server did not answer in time.".into()
            } else if e.is_connect() {
                format!("Could not connect to the server: {}.", root_cause(&e))
            } else {
                format!("The server did not answer properly: {}.", root_cause(&e))
            })
        })?;
    let status = res.status();
    let path_now = res.url().path().to_string();
    let html = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    // A proxy in front of the whole server answers with its sign-in page.
    let asked = path.split('?').next().unwrap_or(path);
    if matches!(status.as_u16(), 401 | 403) || (html && !path_now.ends_with(asked)) {
        return Err(failed(
            "The server asks to sign in before it shows the readings. The app can sign in only to change air conditioners, so the readings must be open to it.",
        ));
    }
    if status.is_server_error() {
        return Err(failed(format!(
            "The server answers with an error ({status})."
        )));
    }
    if !status.is_success() {
        return Err(failed(NOT_OURS));
    }
    res.json().await.map_err(|e| {
        failed(if e.is_timeout() {
            "The server did not answer in time."
        } else {
            NOT_OURS
        })
    })
}

/// The innermost reason of an error: reqwest's own text repeats the address.
fn root_cause(e: &dyn std::error::Error) -> String {
    let mut e = e;
    while let Some(next) = e.source() {
        e = next;
    }
    e.to_string()
}

/// A server address as typed, checked and without a slash at the end.
fn server_address(typed: &str) -> Result<String, MonitorError> {
    let typed = typed.trim().trim_end_matches('/');
    if typed.is_empty() {
        return Err(failed("Enter the server's address."));
    }
    let lower = typed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(failed("The address must start with http:// or https://."));
    }
    match reqwest::Url::parse(typed) {
        Ok(u) if u.has_host() && u.query().is_none() && u.fragment().is_none() => {
            Ok(typed.to_string())
        }
        _ => Err(failed("This is not a valid address.")),
    }
}

/// A page of the server as a full address: a path is taken from the
/// server's origin.
fn absolute(base: &str, page: &str) -> String {
    if page.starts_with("http://") || page.starts_with("https://") {
        page.to_string()
    } else {
        format!("{}/{}", origin_of(base), page.trim_start_matches('/'))
    }
}

/// The scheme and host of a server address: http://climate:8080/x gives
/// http://climate:8080.
fn origin_of(base: &str) -> String {
    let (scheme, rest) = base.split_once("://").unwrap_or(("http", base));
    let host = rest.split('/').next().unwrap_or(rest);
    format!("{scheme}://{host}")
}

/// A path segment with everything but unreserved characters percent-encoded.
fn encode_segment(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The timeline's period as the API's `range` parameter.
fn span_param(span: Option<&str>) -> String {
    match span.and_then(Span::parse) {
        Some(Span::All) => "all".into(),
        Some(Span::Seconds(s)) => s.to_string(),
        None => "86400".into(),
    }
}

/// The period of a timeline request path, for the local service.
fn span_of(path: &str) -> Span {
    path.split(['?', '&'])
        .find_map(|p| p.strip_prefix("range="))
        .and_then(Span::parse)
        .unwrap_or(Span::Seconds(86_400))
}

/// A query parameter of a request path, decoded.
fn query(path: &str, key: &str) -> Option<String> {
    let (_, q) = path.split_once('?')?;
    q.split('&').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        (k == key).then(|| {
            let v = v.replace('+', " ");
            let b = v.as_bytes();
            let mut out = Vec::with_capacity(b.len());
            let mut i = 0;
            while i < b.len() {
                let hex = (b[i] == b'%')
                    .then(|| v.get(i + 1..i + 3))
                    .flatten()
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(n) = hex {
                    out.push(n);
                    i += 3;
                    continue;
                }
                out.push(b[i]);
                i += 1;
            }
            String::from_utf8_lossy(&out).into_owned()
        })
    })
}

/// Checks a config before the app keeps it: the error says what is wrong,
/// as the service would when it starts with it.
#[uniffi::export]
pub fn check_config(json: String) -> Result<(), MonitorError> {
    Config::parse(&json).map(|_| ()).map_err(failed)
}

fn from<T: DeserializeOwned>(v: Value) -> Result<T, MonitorError> {
    serde_json::from_value(v).map_err(failed)
}

impl Monitor {
    fn start_demo(utc_offset: i64, config: Config) -> Result<Arc<Self>, MonitorError> {
        let rt = runtime()?;
        let svc = rt
            .block_on(Service::demo_with_config(utc_offset, config))
            .map_err(failed)?;
        Ok(Arc::new(Monitor {
            rt,
            source: Source::Local(svc),
            app_scanner: false,
            session: Mutex::new(None),
            timeline_cache: tokio::sync::Mutex::new(None),
        }))
    }

    fn start_local(
        config_path: Option<String>,
        database_path: String,
        app_scanner: bool,
    ) -> Result<Arc<Self>, MonitorError> {
        let mut config = match config_path.map(PathBuf::from) {
            Some(p) if p.exists() => Config::load(&p).map_err(failed)?,
            _ => Config::default(),
        };
        // A plan file from somebody else must not choose a weather service:
        // see `set_weather`.
        config.weather = None;
        let rt = runtime()?;
        let svc = rt
            .block_on(Service::start(Options {
                database_url: format!("sqlite://{database_path}"),
                config,
                known_only: false,
                scanner: if app_scanner { "external" } else { "local" }.into(),
                adapters: Default::default(),
                no_thermometer_history: app_scanner,
                sync_thermometer_clocks: false,
                temtop: Default::default(),
                aircon_url: None,
                interval: 60,
            }))
            .map_err(failed)?;
        Ok(Arc::new(Monitor {
            rt,
            source: Source::Local(svc),
            app_scanner,
            session: Mutex::new(None),
            timeline_cache: tokio::sync::Mutex::new(None),
        }))
    }

    fn app_scanner_service(&self) -> Option<&Service> {
        match &self.source {
            Source::Local(svc) if self.app_scanner => Some(svc),
            _ => None,
        }
    }

    fn with_session(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match self.session.lock().unwrap().as_deref() {
            Some(c) => req.header("cookie", c),
            None => req,
        }
    }

    async fn with_ac_controls(&self, mut ac: Value, config: &Value) -> Value {
        let control = config
            .get("control")
            .and_then(Value::as_str)
            .unwrap_or("off");
        ac["control"] = control.into();
        if ac["enabled"] == true
            && control == "sign-in"
            && let Source::Server { base, .. } = &self.source
        {
            let page = config
                .get("sign_in")
                .and_then(Value::as_str)
                .unwrap_or("/oauth2/start");
            ac["sign_in"] = absolute(base, page).into();
            let check = config
                .get("user_info")
                .and_then(Value::as_str)
                .unwrap_or("/oauth2/userinfo");
            ac["signed_in"] = self.answers(&absolute(base, check)).await.into();
        }
        ac
    }

    /// The proxy's user page must accept this session at the configured origin.
    async fn answers(&self, url: &str) -> bool {
        let Source::Server { base, controls, .. } = &self.source else {
            return false;
        };
        if self.session.lock().unwrap().is_none() {
            return false;
        }
        let (Ok(base), Ok(url)) = (reqwest::Url::parse(base), reqwest::Url::parse(url)) else {
            return false;
        };
        if base.origin() != url.origin() || !url.username().is_empty() || url.password().is_some() {
            return false;
        }
        matches!(self.with_session(controls.get(url).timeout(Duration::from_secs(3))).send().await, Ok(r) if r.status().is_success())
    }

    async fn get(&self, path: &str) -> Result<Value, MonitorError> {
        match &self.source {
            Source::Server { base, client, .. } => {
                let res = self
                    .with_session(client.get(format!("{base}{path}")))
                    .send()
                    .await
                    .map_err(failed)?;
                if !res.status().is_success() {
                    return Err(failed(format!("{path}: {}", res.status())));
                }
                res.json().await.map_err(failed)
            }
            Source::Local(svc) => {
                let v = match path.split('?').next().unwrap_or(path) {
                    "/api/config" => {
                        let mut c = serde_json::to_value(&*svc.config).map_err(failed)?;
                        c["control"] = "open".into();
                        c["interval"] = svc.interval.into();
                        Ok(c)
                    }
                    "/api/sensors" => serde_json::to_value(svc.sensors().await.map_err(failed)?),
                    "/api/timeline" => serde_json::to_value(
                        svc.timeline(span_of(path), Some(96))
                            .await
                            .map_err(failed)?,
                    ),
                    "/api/ac" => Ok(svc.ac()),
                    "/api/weather" => serde_json::to_value(svc.weather.answer()),
                    "/api/discover" => serde_json::to_value(svc.discover()),
                    other => return Err(failed(format!("no local answer for {other}"))),
                }
                .map_err(failed)?;
                Ok(v)
            }
        }
    }

    async fn history(
        &self,
        sensor: &str,
        from: i64,
        to: i64,
        points: i64,
        shown: Option<&HistoryView>,
    ) -> Result<Value, MonitorError> {
        match &self.source {
            Source::Local(svc) => {
                let mut answer = svc
                    .history(sensor, Some(from), Some(to), Some(points))
                    .await
                    .map_err(failed)?;
                if let Some(shown) = shown {
                    svc.view_history(
                        &shown.id,
                        shown.revision,
                        (shown.from, shown.to),
                        (from, to),
                        &mut answer,
                    )
                    .await
                    .map_err(failed)?;
                }
                serde_json::to_value(answer).map_err(failed)
            }
            Source::Server { .. } => {
                let mut path = format!(
                    "/api/history?sensor={}&from={from}&to={to}&points={points}",
                    encode_segment(sensor)
                );
                if let Some(shown) = shown {
                    path.push_str(&format!(
                        "&view={}&revision={}&visible_from={}&visible_to={}",
                        encode_segment(&shown.id),
                        shown.revision,
                        shown.from,
                        shown.to
                    ));
                }
                self.get(&path).await
            }
        }
    }

    async fn scene_timeline(
        &self,
        span: Option<&str>,
    ) -> Result<Option<TimelineAnswer>, MonitorError> {
        let span = span_param(span);
        let path = format!("/api/timeline?range={span}&points=96");
        let fetch = async {
            self.get(&path)
                .await
                .ok()
                .map(from::<TimelineAnswer>)
                .transpose()
        };
        let Some(service) = self.app_scanner_service() else {
            return fetch.await;
        };

        // Local readings are saved each sample interval. A faster live-scene refresh can
        // use the same timeline without aggregating the archive again.
        let mut cache = self.timeline_cache.lock().await;
        if let Some(cached) = cache.as_ref()
            && cached.span == span
            && cached.fetched_at.elapsed() < Duration::from_secs(service.interval as u64)
        {
            return Ok(Some(cached.answer.clone()));
        }
        let timeline = fetch.await?;
        *cache = timeline.clone().map(|answer| CachedTimeline {
            span,
            fetched_at: Instant::now(),
            answer,
        });
        Ok(timeline)
    }

    /// The forecast of the service that this device asks, or else what the
    /// server has. Servers of older versions have none.
    async fn weather(&self) -> Option<WeatherAnswer> {
        if let Source::Server { weather, .. } = &self.source {
            let own = weather.answer();
            if own.enabled {
                return Some(own);
            }
        }
        let answer = self.get("/api/weather").await.ok()?;
        serde_json::from_value(answer).ok()
    }

    async fn build(
        &self,
        view: ViewIn,
        extra: Extra,
    ) -> Result<(view::Scene, Option<Vec<Listed>>, Option<Value>), MonitorError> {
        let config = self.get("/api/config").await?;
        let sensors = from(self.get("/api/sensors").await?)?;
        let timeline = self.scene_timeline(extra.span.as_deref()).await?;
        let ac = self.get("/api/ac").await.ok();
        let mut input = Input {
            config: from(config.clone())?,
            sensors,
            timeline,
            ac: ac
                .as_ref()
                .map(|v| from::<AcAnswer>(v.clone()))
                .transpose()?
                .filter(|a| a.enabled),
            history: None,
            weather: self.weather().await,
            view,
        };
        let all = extra
            .limit
            .map(|n| keep(&mut input, &config, n, &extra.chosen));
        let sensor = view::Model::new(&input).panel_sensor();
        if let Some(sensor) = sensor.filter(|_| extra.chart != Some(false)) {
            let to = thermopro_core::live::now() as i64 + 1;
            let start = match extra.range.as_deref() {
                Some("all") => 0,
                Some(r) => to - r.parse::<i64>().unwrap_or(86_400),
                None => to - 86_400,
            };
            input.history = self
                .history(&sensor, start, to, 300, None)
                .await
                .ok()
                .map(from)
                .transpose()?;
        }
        let controls = match ac {
            Some(ac)
                if extra.ac_controls
                    && matches!(self.source, Source::Server { .. })
                    && input.ac.is_some() =>
            {
                Some(self.with_ac_controls(ac, &config).await)
            }
            _ => None,
        };
        Ok((view::scene(&input), all, controls))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_app_timeline_reuses_the_range_until_it_changes_or_a_sensor_is_forgotten() {
        use thermopro_core::model::Sample;

        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("timeline.db");
        let monitor = Monitor::local_with_app_scanner(None, db.to_str().unwrap().into()).unwrap();
        let service = monitor.app_scanner_service().unwrap();
        let mut reading = Sample {
            sensor: "A1B2".into(),
            ts: 60 * (thermopro_core::live::now() as i64 / 60 - 1),
            temperature: 12.0,
            humidity: 45.0,
            co2: None,
            battery: None,
            rssi: None,
        };
        let first =
            |answer: TimelineAnswer| answer.sensors["A1B2"][0]["temperature"].as_f64().unwrap();
        monitor.rt.block_on(async {
            service
                .store
                .put_samples(std::slice::from_ref(&reading))
                .await
                .unwrap();
            assert_eq!(
                first(monitor.scene_timeline(Some("all")).await.unwrap().unwrap()),
                12.0
            );

            reading.temperature = 24.0;
            service
                .store
                .put_samples(std::slice::from_ref(&reading))
                .await
                .unwrap();
            assert_eq!(
                first(monitor.scene_timeline(Some("all")).await.unwrap().unwrap()),
                12.0
            );
            assert_eq!(
                first(monitor.scene_timeline(Some("3600")).await.unwrap().unwrap()),
                24.0
            );
        });

        monitor.forget_sensor("A1B2".into()).unwrap();
        let timeline = monitor
            .rt
            .block_on(monitor.scene_timeline(Some("3600")))
            .unwrap()
            .unwrap();
        assert!(!timeline.sensors.contains_key("A1B2"));
    }

    #[test]
    fn with_a_server_the_own_weather_service_goes_first() {
        // Nothing answers there, neither as the server nor as the service.
        let nowhere = || "http://127.0.0.1:1".to_string();
        let monitor = Monitor::server(nowhere()).unwrap();
        let enabled = || monitor.rt.block_on(monitor.weather()).map(|w| w.enabled);
        assert_eq!(enabled(), None);
        monitor
            .set_weather(nowhere(), "59.91, 10.75".into())
            .unwrap();
        assert_eq!(enabled(), Some(true));
        assert!(monitor.set_weather(nowhere(), "home".into()).is_err());
        monitor.set_weather(String::new(), String::new()).unwrap();
        assert_eq!(enabled(), None);
    }

    #[test]
    fn a_limit_keeps_the_chosen_and_the_placed() {
        let config = serde_json::json!({
            "plan": { "rooms": [{ "id": "k", "name": "Kitchen" }] },
            "sensors": { "C3D4": { "room": "k" }, "F0F0": { "name": "Never heard" } }
        });
        let make = || {
            let sensor = |id: &str| {
                serde_json::json!({ "sensor": id, "name": id, "reading":
                { "temperature": 20.0, "humidity": 50.0, "seen": 1.0 } })
            };
            let mut sensors: Vec<_> = ["A1B2", "B7E1", "C3D4", "E5F6"].map(sensor).to_vec();
            sensors.push(serde_json::json!({ "sensor": "F0F0", "name": "Never heard" }));
            Input {
                sensors: from(serde_json::json!({ "now": 2.0, "sensors": sensors })).unwrap(),
                timeline: Some(
                    from(serde_json::json!({ "from": 0.0, "to": 2.0, "step": 1.0,
                        "sensors": { "A1B2": [], "B7E1": [], "C3D4": [], "E5F6": [] } }))
                    .unwrap(),
                ),
                ..Default::default()
            }
        };
        let shown = |all: &[Listed]| -> Vec<String> {
            let shown = all.iter().filter(|s| s.shown);
            shown.map(|s| s.id.clone()).collect()
        };
        let mut input = make();
        let all = keep(&mut input, &config, 2, &[]);
        assert_eq!(shown(&all), ["C3D4", "A1B2"]);
        assert_eq!(all[0].name, "Kitchen");
        // One without a reading takes no place and stays.
        let left: Vec<_> = input
            .sensors
            .sensors
            .iter()
            .map(|s| &s.sensor[..])
            .collect();
        assert_eq!(left, ["A1B2", "C3D4", "F0F0"]);
        assert_eq!(input.timeline.unwrap().sensors.len(), 2);

        let all = keep(&mut make(), &config, 2, &["E5F6".into()]);
        assert_eq!(shown(&all), ["E5F6"]);
        // A chosen one that is gone is no choice.
        let all = keep(&mut make(), &config, 2, &["D0D0".into()]);
        assert_eq!(shown(&all), ["C3D4", "A1B2"]);
        let all = keep(&mut make(), &config, 9, &[]);
        assert_eq!(shown(&all).len(), 4);
    }

    #[test]
    fn origin_drops_the_path() {
        assert_eq!(origin_of("http://climate:8080"), "http://climate:8080");
        assert_eq!(origin_of("https://h.example/climate"), "https://h.example");
    }

    #[test]
    fn a_page_is_taken_from_the_origin() {
        assert_eq!(
            absolute("https://h.example/climate", "/oauth2/start"),
            "https://h.example/oauth2/start"
        );
        assert_eq!(
            absolute("http://c:8080", "https://auth.example/x"),
            "https://auth.example/x"
        );
    }

    #[test]
    fn a_name_is_one_segment() {
        assert_eq!(encode_segment("Living room"), "Living%20room");
        assert_eq!(encode_segment("a/b"), "a%2Fb");
    }

    #[test]
    fn checks_a_config() {
        assert!(check_config(r#"{"sensors": {"A1B2": {"name": "Hall"}}}"#.into()).is_ok());
        let e = check_config(r#"{"sensors": {"A1B2": {"room": "nowhere"}}}"#.into()).unwrap_err();
        assert!(e.to_string().contains("nowhere"), "{e}");
    }

    #[test]
    fn query_decodes() {
        let p = "/api/history?sensor=A1%20B2&from=10&x=%zz";
        assert_eq!(super::query(p, "sensor").as_deref(), Some("A1 B2"));
        assert_eq!(super::query(p, "from").as_deref(), Some("10"));
        assert_eq!(super::query(p, "x").as_deref(), Some("%zz"));
        assert_eq!(super::query(p, "to"), None);
    }
}
