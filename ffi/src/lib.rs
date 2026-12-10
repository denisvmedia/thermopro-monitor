//! The Rust core of thermopro-monitor for the native desktop apps, through
//! UniFFI.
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
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;
use thermopro_core::config::Config;
use thermopro_core::service::{Options, Service, Span};
use thermopro_core::view::{self, Input, ViewIn};

uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Error)]
pub enum MonitorError {
    Failed { message: String },
}

impl std::fmt::Display for MonitorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let MonitorError::Failed { message } = self;
        f.write_str(message)
    }
}

impl std::error::Error for MonitorError {}

fn failed(e: impl std::fmt::Display) -> MonitorError {
    MonitorError::Failed {
        message: format!("{e:#}"),
    }
}

enum Source {
    Local(Arc<Service>),
    Server {
        base: String,
        client: reqwest::Client,
    },
}

#[derive(uniffi::Object)]
pub struct Monitor {
    rt: tokio::runtime::Runtime,
    source: Source,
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
        let config = match config_path.map(PathBuf::from) {
            Some(p) if p.exists() => Config::load(&p).map_err(failed)?,
            _ => Config::default(),
        };
        let rt = runtime()?;
        let svc = rt
            .block_on(Service::start(Options {
                database_url: format!("sqlite://{database_path}"),
                config,
                known_only: false,
                scanner: "local".into(),
                adapter: None,
                aircon_url: None,
                interval: 60,
            }))
            .map_err(failed)?;
        Ok(Arc::new(Monitor {
            rt,
            source: Source::Local(svc),
        }))
    }

    /// Reads another thermopro-monitor's API, such as http://climate:8080.
    #[uniffi::constructor]
    pub fn server(url: String) -> Result<Arc<Self>, MonitorError> {
        let base = url.trim_end_matches('/').to_string();
        if !(base.starts_with("http://") || base.starts_with("https://")) {
            return Err(failed(
                "the server address must start with http:// or https://",
            ));
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(failed)?;
        Ok(Arc::new(Monitor {
            rt: runtime()?,
            source: Source::Server { base, client },
        }))
    }

    /// The scene, as JSON, for a view as JSON: `layer`, `idx`, `sel`,
    /// `layout`, `heat_cols` (as in parity/README.md), `range` and `span`.
    pub fn scene(&self, view_json: String) -> Result<String, MonitorError> {
        let raw: Value = serde_json::from_str(&view_json).map_err(failed)?;
        let view: ViewIn = serde_json::from_value(raw.clone()).map_err(failed)?;
        let extra: Extra = serde_json::from_value(raw).unwrap_or_default();
        let scene = self.rt.block_on(self.build(view, extra))?;
        serde_json::to_string(&scene).map_err(failed)
    }

    /// The air conditioners as the API gives them (`enabled`, `connected`,
    /// `units`), with the config's `control`: `open`, `sign-in` or `off`.
    /// Without an air conditioner service, `enabled` is false.
    pub fn air_conditioners(&self) -> Result<String, MonitorError> {
        self.rt.block_on(async {
            let mut ac = self.get("/api/ac").await?;
            let config = self.get("/api/config").await?;
            ac["control"] = config.get("control").cloned().unwrap_or("off".into());
            serde_json::to_string(&ac).map_err(failed)
        })
    }

    /// Sends a change to an air conditioner, as JSON with any of `status`
    /// (ON or OFF), `temperature`, `mode` and `fan_mode`. The server keeps
    /// it as pending until the unit confirms it.
    pub fn change_air_conditioner(
        &self,
        name: String,
        command_json: String,
    ) -> Result<(), MonitorError> {
        let Source::Server { base, client } = &self.source else {
            return Err(failed("this computer has no air conditioner service"));
        };
        // The server takes a change only from its own origin, as a guard
        // against other sites in a browser. This app is the server's own
        // client, so it names the server as its origin.
        let origin = origin_of(base);
        self.rt.block_on(async {
            let res = client
                .post(format!("{base}/api/ac/{}", encode_segment(&name)))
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

fn from<T: DeserializeOwned>(v: Value) -> Result<T, MonitorError> {
    serde_json::from_value(v).map_err(failed)
}

impl Monitor {
    async fn get(&self, path: &str) -> Result<Value, MonitorError> {
        match &self.source {
            Source::Server { base, client } => {
                let res = client
                    .get(format!("{base}{path}"))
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
                    other => return Err(failed(format!("no local answer for {other}"))),
                }
                .map_err(failed)?;
                Ok(v)
            }
        }
    }

    async fn history(&self, sensor: &str, range: Option<&str>) -> Result<Value, MonitorError> {
        let to = thermopro_core::live::now() as i64 + 1;
        let from = match range {
            Some("all") => 0,
            Some(r) => to - r.parse::<i64>().unwrap_or(86_400),
            None => to - 86_400,
        };
        match &self.source {
            Source::Local(svc) => serde_json::to_value(
                svc.history(sensor, Some(from), Some(to), Some(300))
                    .await
                    .map_err(failed)?,
            )
            .map_err(failed),
            Source::Server { .. } => {
                self.get(&format!(
                    "/api/history?sensor={sensor}&from={from}&to={to}&points=300"
                ))
                .await
            }
        }
    }

    async fn build(&self, view: ViewIn, extra: Extra) -> Result<view::Scene, MonitorError> {
        let mut input = Input {
            config: from(self.get("/api/config").await?)?,
            sensors: from(self.get("/api/sensors").await?)?,
            timeline: self
                .get(&format!(
                    "/api/timeline?range={}&points=96",
                    span_param(extra.span.as_deref())
                ))
                .await
                .ok()
                .map(from)
                .transpose()?,
            ac: self.get("/api/ac").await.ok().map(from).transpose()?,
            history: None,
            view,
        };
        if let Some(sensor) = view::Model::new(&input).panel_sensor() {
            input.history = self
                .history(&sensor, extra.range.as_deref())
                .await
                .ok()
                .map(from)
                .transpose()?;
        }
        Ok(view::scene(&input))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_drops_the_path() {
        assert_eq!(origin_of("http://climate:8080"), "http://climate:8080");
        assert_eq!(origin_of("https://h.example/climate"), "https://h.example");
    }

    #[test]
    fn a_name_is_one_segment() {
        assert_eq!(encode_segment("Living room"), "Living%20room");
        assert_eq!(encode_segment("a/b"), "a%2Fb");
    }
}
