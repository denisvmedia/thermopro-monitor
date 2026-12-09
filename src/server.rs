//! The web server: the page, the JSON API and the metrics.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use thermopro_core::aircon::Aircon;
use thermopro_core::config::Config;
use thermopro_core::live::{Live, now};
use thermopro_core::model::{Bucket, Reading};
use thermopro_core::store::Store;

const INDEX: &str = include_str!("../web/index.html");

/// The most points one history answer holds.
const MAX_POINTS: i64 = 2000;

/// Who may change the air conditioners.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// Anyone who can open the page.
    Open,
    /// Requests that carry this header, set by an authenticating proxy in
    /// front (such as oauth2-proxy). The page links to `sign_in` to log in.
    Header {
        name: String,
        sign_in: String,
        user_info: String,
    },
    /// Nobody: the page only shows the state.
    Off,
}

#[derive(Clone)]
pub struct App {
    pub live: Arc<Live>,
    pub store: Arc<Store>,
    pub config: Arc<Config>,
    pub aircon: Arc<Aircon>,
    pub control: Control,
    pub interval: i64,
}

pub fn router(app: App) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/api/config", get(config))
        .route("/api/sensors", get(sensors))
        .route("/api/discover", get(discover))
        .route("/api/history", get(history))
        .route("/api/timeline", get(timeline))
        .route("/api/ac", get(ac_list))
        .route("/api/ac/{name}", post(ac_change))
        .merge(metrics_router(app.clone()))
        .with_state(app)
}

/// The routes for Prometheus and for other instances: metrics, health and
/// the latest readings. Served on their own port when --metrics-listen is set.
pub fn metrics_router(app: App) -> Router<App> {
    let _ = app;
    Router::new()
        .route("/metrics", get(metrics))
        .route("/healthz", get(|| async { "ok\n" }))
        .route("/api/live", get(live))
}

async fn index() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'",
            ),
            (header::REFERRER_POLICY, "same-origin"),
        ],
        INDEX,
    )
        .into_response()
}

#[derive(Serialize)]
struct ConfigAnswer {
    #[serde(flatten)]
    config: Config,
    /// "open", "sign-in" or "off".
    control: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    sign_in: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_info: Option<String>,
    interval: i64,
}

async fn config(State(app): State<App>) -> Json<ConfigAnswer> {
    let (control, sign_in, user_info) = match &app.control {
        Control::Open => ("open", None, None),
        Control::Header {
            sign_in, user_info, ..
        } => ("sign-in", Some(sign_in.clone()), Some(user_info.clone())),
        Control::Off => ("off", None, None),
    };
    Json(ConfigAnswer {
        config: (*app.config).clone(),
        control,
        sign_in,
        user_info,
        interval: app.interval,
    })
}

#[derive(Serialize)]
struct LiveAnswer {
    scanning: bool,
    readings: Vec<Reading>,
    heard: Vec<Reading>,
}

async fn live(State(app): State<App>) -> Json<LiveAnswer> {
    Json(LiveAnswer {
        scanning: app.live.scanning.load(std::sync::atomic::Ordering::Relaxed),
        readings: app.live.readings(),
        heard: app.live.heard(thermopro_core::live::now()),
    })
}

#[derive(Serialize)]
struct DiscoverAnswer {
    now: f64,
    scanning: bool,
    /// Whether this instance records only the sensors in its config file.
    known_only: bool,
    /// Every thermometer heard in the last ten minutes.
    sensors: Vec<Reading>,
}

/// For finding new sensors: every thermometer in range, recorded or not.
async fn discover(State(app): State<App>) -> Json<DiscoverAnswer> {
    let now = thermopro_core::live::now();
    Json(DiscoverAnswer {
        now,
        scanning: app.live.scanning.load(std::sync::atomic::Ordering::Relaxed),
        known_only: app.live.known_only(),
        sensors: app.live.heard(now),
    })
}

#[derive(Serialize)]
struct SensorsAnswer {
    now: f64,
    scanning: bool,
    /// Seconds between stored samples.
    interval: i64,
    sensors: Vec<SensorEntry>,
}

#[derive(Serialize)]
struct SensorEntry {
    sensor: String,
    name: String,
    /// The latest reading heard since the start, or the newest stored one.
    #[serde(skip_serializing_if = "Option::is_none")]
    reading: Option<Reading>,
}

async fn sensors(State(app): State<App>) -> Result<Json<SensorsAnswer>, AppError> {
    let mut names = app.live.names().clone();
    for s in app.store.sensors().await? {
        names.entry(s.id).or_insert(s.name);
    }
    let live = app.live.readings();
    let stored = app.store.latest().await?;
    let mut ids: Vec<String> = names.keys().cloned().collect();
    ids.extend(live.iter().map(|r| r.sensor.clone()));
    ids.extend(stored.iter().map(|s| s.sensor.clone()));
    ids.sort();
    ids.dedup();
    let sensors = ids
        .into_iter()
        .map(|id| {
            let name = names.get(&id).cloned().unwrap_or_else(|| id.clone());
            let reading = live.iter().find(|r| r.sensor == id).cloned().or_else(|| {
                stored.iter().find(|s| s.sensor == id).map(|s| Reading {
                    sensor: id.clone(),
                    name: name.clone(),
                    temperature: s.temperature,
                    humidity: s.humidity,
                    battery: s.battery,
                    rssi: s.rssi,
                    seen: s.ts as f64,
                })
            });
            SensorEntry {
                sensor: id,
                name,
                reading,
            }
        })
        .collect();
    Ok(Json(SensorsAnswer {
        now: now(),
        scanning: app.live.scanning.load(std::sync::atomic::Ordering::Relaxed),
        interval: app.interval,
        sensors,
    }))
}

#[derive(Deserialize)]
struct HistoryQuery {
    sensor: String,
    /// Unix seconds; default one day before `to`.
    from: Option<i64>,
    /// Unix seconds; default now.
    to: Option<i64>,
    /// Wanted number of points; the step is rounded to whole intervals.
    points: Option<i64>,
}

#[derive(Serialize)]
struct HistoryAnswer {
    sensor: String,
    from: i64,
    to: i64,
    step: i64,
    points: Vec<Bucket>,
}

/// The bucket size for a range: whole sample intervals, at most `MAX_POINTS`.
pub fn step_for(from: i64, to: i64, points: i64, interval: i64) -> i64 {
    let points = points.clamp(1, MAX_POINTS);
    let raw = ((to - from).max(1) + points - 1) / points;
    let intervals = (raw + interval - 1) / interval;
    intervals.max(1) * interval
}

async fn history(
    State(app): State<App>,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<HistoryAnswer>, AppError> {
    let to = q.to.unwrap_or_else(|| now() as i64 + 1);
    let from = q.from.unwrap_or(to - 86_400);
    if from >= to {
        return Err(AppError::BadRequest("from must be before to".into()));
    }
    // A range that starts before the first sample (such as "all") starts there.
    let from = match app.store.first_ts(&q.sensor).await? {
        Some(first) if first > from && first < to => first,
        _ => from,
    };
    let step = step_for(from, to, q.points.unwrap_or(500), app.interval);
    let points = app.store.history(&q.sensor, from, to, step).await?;
    Ok(Json(HistoryAnswer {
        sensor: q.sensor,
        from,
        to,
        step,
        points,
    }))
}

#[derive(Deserialize)]
struct TimelineQuery {
    /// How far back, in hours; default 24, at most 24 * 31.
    hours: Option<i64>,
    /// Points per sensor; default 96.
    points: Option<i64>,
}

#[derive(Serialize)]
struct TimelineAnswer {
    from: i64,
    to: i64,
    step: i64,
    /// Sensor -> one bucket per step that has data, oldest first.
    sensors: BTreeMap<String, Vec<Bucket>>,
    /// Sensor -> average humidity per bucket, aligned with `sensors`.
    humidity: BTreeMap<String, Vec<f64>>,
}

/// All sensors over the same buckets, for the time slider.
async fn timeline(
    State(app): State<App>,
    Query(q): Query<TimelineQuery>,
) -> Result<Json<TimelineAnswer>, AppError> {
    let hours = q.hours.unwrap_or(24).clamp(1, 24 * 31);
    let points = q.points.unwrap_or(96).clamp(4, 500);
    let step = step_for(0, hours * 3600, points, app.interval);
    let to = (now() as i64 / step + 1) * step;
    let from = to - step * points;
    let mut ids: Vec<String> = app.live.names().keys().cloned().collect();
    ids.extend(app.store.latest().await?.into_iter().map(|s| s.sensor));
    ids.sort();
    ids.dedup();
    let mut sensors = BTreeMap::new();
    let mut humidity = BTreeMap::new();
    for id in ids {
        let b = app.store.history(&id, from, to, step).await?;
        humidity.insert(id.clone(), b.iter().map(|x| x.humidity).collect());
        sensors.insert(id, b);
    }
    Ok(Json(TimelineAnswer {
        from,
        to,
        step,
        sensors,
        humidity,
    }))
}

async fn ac_list(State(app): State<App>) -> Json<Value> {
    if !app.aircon.enabled() {
        return Json(serde_json::json!({"enabled": false, "units": []}));
    }
    let mut v = app
        .aircon
        .view()
        .unwrap_or_else(|| serde_json::json!({"connected": false, "units": []}));
    v["enabled"] = Value::Bool(true);
    Json(v)
}

/// True when a state-changing request comes from this page: browsers send
/// Sec-Fetch-Site with every fetch, older ones an Origin that matches Host.
pub fn same_origin(headers: &HeaderMap) -> bool {
    let get = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if let Some(site) = get("sec-fetch-site") {
        return site == "same-origin";
    }
    match (get("origin"), get("x-forwarded-host").or(get("host"))) {
        (Some(origin), Some(host)) => {
            origin == format!("https://{host}") || origin == format!("http://{host}")
        }
        _ => false,
    }
}

async fn ac_change(
    State(app): State<App>,
    Path(name): Path<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let fail = |status: StatusCode, msg: &str| {
        (status, Json(serde_json::json!({"error": msg}))).into_response()
    };
    let user = match &app.control {
        Control::Off => return fail(StatusCode::FORBIDDEN, "changes are turned off"),
        Control::Open => None,
        Control::Header { name: h, .. } => match headers
            .get(h.as_str())
            .and_then(|v| v.to_str().ok())
            .filter(|v| !v.is_empty())
        {
            Some(u) => Some(u.to_string()),
            None => {
                return fail(
                    StatusCode::UNAUTHORIZED,
                    "sign in to change the air conditioners",
                );
            }
        },
    };
    if !same_origin(&headers) {
        return fail(StatusCode::FORBIDDEN, "cross-site request");
    }
    if headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("application/json"))
        != Some(true)
    {
        return fail(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "expected application/json",
        );
    }
    if body.len() > 4096 {
        return fail(StatusCode::PAYLOAD_TOO_LARGE, "body too large");
    }
    let Ok(json) = serde_json::from_slice::<Value>(&body) else {
        return fail(StatusCode::BAD_REQUEST, "invalid JSON");
    };
    if !json.is_object() {
        return fail(StatusCode::BAD_REQUEST, "expected a JSON object");
    }
    // For the service's log: the readable name that the proxy sends next to
    // the user ID (oauth2-proxy: X-Forwarded-Preferred-Username or
    // X-Forwarded-Email), only when the user header itself passed the check.
    let shown = user.as_ref().map(|u| {
        ["x-forwarded-preferred-username", "x-forwarded-email"]
            .iter()
            .find_map(|h| {
                headers
                    .get(*h)
                    .and_then(|v| v.to_str().ok())
                    .filter(|v| !v.is_empty())
            })
            .map(str::to_string)
            .unwrap_or_else(|| u.clone())
    });
    match app.aircon.change(&name, json, shown.as_deref()).await {
        Ok((status, body)) => (
            StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY),
            Json(body),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("forwarding a change for {name}: {e:#}");
            fail(
                StatusCode::BAD_GATEWAY,
                "the air conditioner service did not answer",
            )
        }
    }
}

async fn metrics(State(app): State<App>) -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
        app.live.metrics(),
    )
        .into_response()
}

pub enum AppError {
    BadRequest(String),
    Internal(anyhow::Error),
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Internal(e)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m).into_response(),
            AppError::Internal(e) => {
                tracing::error!("request failed: {e:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error\n").into_response()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn steps() {
        assert_eq!(step_for(0, 86_400, 500, 60), 180);
        assert_eq!(step_for(0, 600, 500, 60), 60);
        // A year at most MAX_POINTS points.
        let s = step_for(0, 365 * 86_400, 100_000, 60);
        assert!(365 * 86_400 / s <= MAX_POINTS);
        assert_eq!(s % 60, 0);
    }

    #[tokio::test]
    async fn api_end_to_end() {
        use axum::body::Body;
        use axum::http::Request;
        use thermopro_core::frame::Frame;
        use tower::ServiceExt;

        let live = Live::new(
            BTreeMap::from([
                ("A1B2".into(), "Balcony".into()),
                ("C3D4".into(), "Office".into()),
            ]),
            true,
        );
        let t = now();
        live.record(
            "02:00:00:00:A1:B2",
            Frame {
                temperature: 2.8,
                humidity: 76.0,
                battery: Some(100),
            },
            Some(-70),
            t,
        );
        let store = Arc::new(Store::open("sqlite::memory:").await.unwrap());
        store.put_samples(&live.samples(t, 60)).await.unwrap();
        let app = router(App {
            live,
            store,
            config: Arc::new(Config::default()),
            aircon: Aircon::new(None),
            control: Control::Off,
            interval: 60,
        });

        let get = |uri: &str| Request::get(uri).body(Body::empty()).unwrap();
        let res = app.clone().oneshot(get("/api/sensors")).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let sensors = v["sensors"].as_array().unwrap();
        assert_eq!(sensors.len(), 2);
        assert_eq!(sensors[0]["name"], "Balcony");
        assert_eq!(sensors[0]["reading"]["temperature"], 2.8);
        assert!(sensors[1].get("reading").is_none());

        let res = app
            .clone()
            .oneshot(get("/api/history?sensor=A1B2"))
            .await
            .unwrap();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["points"].as_array().unwrap().len(), 1);

        let res = app
            .clone()
            .oneshot(get("/api/history?sensor=A1B2&from=10&to=5"))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let res = app.clone().oneshot(get("/api/live")).await.unwrap();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["readings"][0]["sensor"], "A1B2");

        let res = app
            .clone()
            .oneshot(get("/api/timeline?hours=1&points=12"))
            .await
            .unwrap();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["step"], 300);
        assert_eq!(v["sensors"]["A1B2"].as_array().unwrap().len(), 1);
        assert!(v["sensors"]["C3D4"].as_array().unwrap().is_empty());

        let res = app.clone().oneshot(get("/api/ac")).await.unwrap();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["enabled"],
            false
        );

        let res = app.clone().oneshot(get("/")).await.unwrap();
        assert!(
            res.headers()[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .contains("default-src 'none'")
        );
    }

    fn post(uri: &str, headers: &[(&str, &str)]) -> axum::http::Request<axum::body::Body> {
        let mut b = axum::http::Request::post(uri).header("content-type", "application/json");
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        b.body(axum::body::Body::from(r#"{"temperature": 22}"#))
            .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn changes_need_the_right_caller() {
        use tower::ServiceExt;
        let app = |control: Control| {
            router(App {
                live: Live::new(BTreeMap::new(), false),
                store: Arc::new(futures_lite_block(Store::open("sqlite::memory:"))),
                config: Arc::new(Config::default()),
                // Nothing listens there: a request that passes the checks gets 502.
                aircon: Aircon::new(Some("http://127.0.0.1:9".into())),
                control,
                interval: 60,
            })
        };
        let header = Control::Header {
            name: "x-forwarded-user".into(),
            sign_in: "/oauth2/start".into(),
            user_info: "/oauth2/userinfo".into(),
        };
        let status = |r: Response| r.status();
        let same = ("sec-fetch-site", "same-origin");
        assert_eq!(
            status(
                app(Control::Off)
                    .oneshot(post("/api/ac/Bedroom", &[same]))
                    .await
                    .unwrap()
            ),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            status(
                app(header.clone())
                    .oneshot(post("/api/ac/Bedroom", &[same]))
                    .await
                    .unwrap()
            ),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            status(
                app(header.clone())
                    .oneshot(post(
                        "/api/ac/Bedroom",
                        &[("x-forwarded-user", "me"), ("sec-fetch-site", "cross-site")]
                    ))
                    .await
                    .unwrap()
            ),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            status(
                app(header)
                    .oneshot(post("/api/ac/Bedroom", &[("x-forwarded-user", "me"), same]))
                    .await
                    .unwrap()
            ),
            StatusCode::BAD_GATEWAY
        );
        assert_eq!(
            status(
                app(Control::Open)
                    .oneshot(post("/api/ac/Bedroom", &[]))
                    .await
                    .unwrap()
            ),
            StatusCode::FORBIDDEN
        );
    }

    fn futures_lite_block<F: std::future::Future<Output = anyhow::Result<Store>>>(f: F) -> Store {
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f)).unwrap()
    }

    #[test]
    fn origin_checks() {
        let h = |pairs: &[(&'static str, &'static str)]| {
            let mut m = HeaderMap::new();
            for (k, v) in pairs {
                m.insert(*k, v.parse().unwrap());
            }
            m
        };
        assert!(same_origin(&h(&[("sec-fetch-site", "same-origin")])));
        assert!(!same_origin(&h(&[("sec-fetch-site", "same-site")])));
        assert!(same_origin(&h(&[
            ("origin", "https://climate.example"),
            ("host", "climate.example")
        ])));
        assert!(!same_origin(&h(&[
            ("origin", "https://evil.example"),
            ("host", "climate.example")
        ])));
        assert!(!same_origin(&h(&[])));
    }
}
