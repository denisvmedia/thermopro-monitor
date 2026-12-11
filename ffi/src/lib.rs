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
#[cfg(feature = "server")]
use std::sync::Mutex;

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
    #[cfg(feature = "server")]
    Server {
        base: String,
        client: reqwest::Client,
    },
}

#[derive(uniffi::Object)]
pub struct Monitor {
    rt: tokio::runtime::Runtime,
    source: Source,
    /// The cookies of a sign-in to the server (see `set_session`), sent
    /// with every request.
    #[cfg(feature = "server")]
    session: Mutex<Option<String>>,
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
            #[cfg(feature = "server")]
            session: Mutex::new(None),
        }))
    }

    /// The scene, as JSON, for a view as JSON: `layer`, `idx`, `sel`,
    /// `layout`, `heat_cols` (as in parity/README.md), `range`, `span` and
    /// `chart`.
    pub fn scene(&self, view_json: String) -> Result<String, MonitorError> {
        let raw: Value = serde_json::from_str(&view_json).map_err(failed)?;
        let view: ViewIn = serde_json::from_value(raw.clone()).map_err(failed)?;
        let extra: Extra = serde_json::from_value(raw).unwrap_or_default();
        let scene = self.rt.block_on(self.build(view, extra))?;
        serde_json::to_string(&scene).map_err(failed)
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
        let history = self.rt.block_on(self.history(&sensor, from, to, points))?;
        let data: view::HistoryAnswer = self::from(history)?;
        serde_json::to_string(&view::chart_data(&data)).map_err(failed)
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

#[cfg(feature = "server")]
#[uniffi::export]
impl Monitor {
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
            session: Mutex::new(None),
        }))
    }

    /// The air conditioners as the API gives them (`enabled`, `connected`,
    /// `units`), with the config's `control` (`open`, `sign-in` or `off`)
    /// and, with sign-in, the server's `sign_in` page as a full address and
    /// whether this monitor's session is `signed_in`. Without an air
    /// conditioner service, `enabled` is false.
    pub fn air_conditioners(&self) -> Result<String, MonitorError> {
        self.rt.block_on(async {
            let mut ac = self.get("/api/ac").await?;
            let config = self.get("/api/config").await?;
            let control = config
                .get("control")
                .and_then(Value::as_str)
                .unwrap_or("off");
            ac["control"] = control.into();
            if control == "sign-in"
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
        let Source::Server { base, client } = &self.source else {
            return Err(failed("this computer has no air conditioner service"));
        };
        // The server takes a change only from its own origin, as a guard
        // against other sites in a browser. This app is the server's own
        // client, so it names the server as its origin.
        let origin = origin_of(base);
        self.rt.block_on(async {
            let res = self
                .with_session(client.post(format!("{base}/api/ac/{}", encode_segment(&name))))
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

#[cfg(feature = "server")]
/// A page of the server as a full address: a path is taken from the
/// server's origin.
fn absolute(base: &str, page: &str) -> String {
    if page.starts_with("http://") || page.starts_with("https://") {
        page.to_string()
    } else {
        format!("{}/{}", origin_of(base), page.trim_start_matches('/'))
    }
}

#[cfg(feature = "server")]
/// The scheme and host of a server address: http://climate:8080/x gives
/// http://climate:8080.
fn origin_of(base: &str) -> String {
    let (scheme, rest) = base.split_once("://").unwrap_or(("http", base));
    let host = rest.split('/').next().unwrap_or(rest);
    format!("{scheme}://{host}")
}

#[cfg(feature = "server")]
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

/// Whether this build can read a server and its air conditioners. The
/// standalone build cannot.
#[uniffi::export]
pub fn has_server_support() -> bool {
    cfg!(feature = "server")
}

fn from<T: DeserializeOwned>(v: Value) -> Result<T, MonitorError> {
    serde_json::from_value(v).map_err(failed)
}

impl Monitor {
    #[cfg(feature = "server")]
    fn with_session(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match self.session.lock().unwrap().as_deref() {
            Some(c) => req.header("cookie", c),
            None => req,
        }
    }

    #[cfg(feature = "server")]
    /// Whether a page of the server answers with success, with the session:
    /// the proxy's user page does for a signed-in session only.
    async fn answers(&self, url: &str) -> bool {
        let Source::Server { client, .. } = &self.source else {
            return false;
        };
        if self.session.lock().unwrap().is_none() {
            return false;
        }
        // A redirect to the sign-in page is no answer.
        matches!(self.with_session(client.get(url)).send().await, Ok(r) if r.status().is_success() && r.url().as_str() == url)
    }

    async fn get(&self, path: &str) -> Result<Value, MonitorError> {
        match &self.source {
            #[cfg(feature = "server")]
            Source::Server { base, client } => {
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
    ) -> Result<Value, MonitorError> {
        match &self.source {
            Source::Local(svc) => serde_json::to_value(
                svc.history(sensor, Some(from), Some(to), Some(points))
                    .await
                    .map_err(failed)?,
            )
            .map_err(failed),
            #[cfg(feature = "server")]
            Source::Server { .. } => {
                self.get(&format!(
                    "/api/history?sensor={sensor}&from={from}&to={to}&points={points}"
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
        let sensor = view::Model::new(&input).panel_sensor();
        if let Some(sensor) = sensor.filter(|_| extra.chart != Some(false)) {
            let to = thermopro_core::live::now() as i64 + 1;
            let start = match extra.range.as_deref() {
                Some("all") => 0,
                Some(r) => to - r.parse::<i64>().unwrap_or(86_400),
                None => to - 86_400,
            };
            input.history = self
                .history(&sensor, start, to, 300)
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

    #[cfg(feature = "server")]
    #[test]
    fn origin_drops_the_path() {
        assert_eq!(origin_of("http://climate:8080"), "http://climate:8080");
        assert_eq!(origin_of("https://h.example/climate"), "https://h.example");
    }

    #[cfg(feature = "server")]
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

    #[cfg(feature = "server")]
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
