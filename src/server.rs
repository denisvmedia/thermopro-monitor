//! The web server: the page, the JSON API and the metrics.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use thermopro_core::config::Config;
use thermopro_core::service::{
    self, DiscoverAnswer, HistoryAnswer, LiveAnswer, SensorsAnswer, Service, TimelineAnswer,
};

use thermopro_core::view::OutdoorAnswer;

const INDEX: &str = include_str!("../web/index.html");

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
    pub svc: Arc<Service>,
    pub control: Control,
}

pub fn router(app: App) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/api/config", get(config))
        .route("/api/sensors", get(sensors))
        .route("/api/discover", get(discover))
        .route("/api/history", get(history))
        .route("/api/history/view", get(close_history_view))
        .route("/api/history/retry", post(retry_history))
        .route("/api/timeline", get(timeline))
        .route("/api/weather", get(weather))
        .route("/figures/{file}", get(figure))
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
        config: Config {
            // It says where home is.
            weather: None,
            ..(*app.svc.config).clone()
        },
        control,
        sign_in,
        user_info,
        interval: app.svc.interval,
    })
}

async fn weather(State(app): State<App>) -> Result<Json<OutdoorAnswer>, AppError> {
    Ok(Json(app.svc.outdoor().await?))
}

/// A picture of the children dressed for the weather, such as `cool.webp`.
async fn figure(Path(file): Path<String>) -> Response {
    let picture = file
        .strip_suffix(".webp")
        .and_then(thermopro_core::figures::picture);
    match picture {
        Some(bytes) => (
            [
                (header::CONTENT_TYPE, "image/webp"),
                (header::CACHE_CONTROL, "max-age=86400"),
            ],
            bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn live(State(app): State<App>) -> Json<LiveAnswer> {
    Json(app.svc.live_answer())
}

/// For finding new sensors: every thermometer in range, recorded or not.
async fn discover(State(app): State<App>) -> Json<DiscoverAnswer> {
    Json(app.svc.discover())
}

async fn sensors(State(app): State<App>) -> Result<Json<SensorsAnswer>, AppError> {
    Ok(Json(app.svc.sensors().await?))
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
    view: Option<String>,
    revision: Option<u64>,
    visible_from: Option<i64>,
    visible_to: Option<i64>,
}

async fn history(
    State(app): State<App>,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<HistoryAnswer>, AppError> {
    let mut answer = app.svc.history(&q.sensor, q.from, q.to, q.points).await?;
    if let Some(view) = &q.view {
        let (Some(revision), Some(from), Some(to)) = (q.revision, q.visible_from, q.visible_to)
        else {
            return Err(service::Error::BadRequest(
                "history view requires a revision and range".into(),
            )
            .into());
        };
        let loaded = (q.from.unwrap_or(answer.from), q.to.unwrap_or(answer.to));
        app.svc
            .view_history(view, revision, (from, to), loaded, &mut answer)
            .await?;
    }
    Ok(Json(answer))
}

#[derive(Deserialize)]
struct HistoryViewQuery {
    view: String,
    revision: u64,
}

#[derive(Deserialize)]
struct HistoryRetry {
    view: String,
    revision: u64,
    sensor: String,
}

async fn retry_history(
    State(app): State<App>,
    headers: HeaderMap,
    Json(q): Json<HistoryRetry>,
) -> Result<StatusCode, AppError> {
    if !same_origin(&headers) {
        return Ok(StatusCode::FORBIDDEN);
    }
    if app
        .svc
        .retry_history(&q.view, q.revision, &q.sensor)
        .await?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Ok(StatusCode::CONFLICT)
    }
}

async fn close_history_view(
    State(app): State<App>,
    Query(q): Query<HistoryViewQuery>,
) -> Result<StatusCode, AppError> {
    app.svc.close_history_view(&q.view, q.revision)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct TimelineQuery {
    /// How far back: seconds, or "all" for all the history.
    range: Option<String>,
    /// How far back, in hours, when `range` is not given; default 24.
    hours: Option<i64>,
    /// Points per sensor; default 96.
    points: Option<i64>,
}

/// All sensors over the same buckets, for the time slider.
async fn timeline(
    State(app): State<App>,
    Query(q): Query<TimelineQuery>,
) -> Result<Json<TimelineAnswer>, AppError> {
    let span = match q.range.as_deref() {
        Some(r) => service::Span::parse(r).ok_or(service::Error::BadRequest(
            "range must be seconds or all".into(),
        ))?,
        None => service::Span::Seconds(q.hours.unwrap_or(24) * 3600),
    };
    Ok(Json(app.svc.timeline(span, q.points).await?))
}

async fn ac_list(State(app): State<App>) -> Json<Value> {
    Json(app.svc.ac())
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
    match app.svc.aircon.change(&name, json, shown.as_deref()).await {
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
        app.svc.live.metrics(),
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

impl From<service::Error> for AppError {
    fn from(e: service::Error) -> Self {
        match e {
            service::Error::BadRequest(m) => AppError::BadRequest(m),
            service::Error::Internal(e) => AppError::Internal(e),
        }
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
    use thermopro_core::aircon::Aircon;
    use thermopro_core::live::{Live, now};
    use thermopro_core::store::Store;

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
            svc: Service::new(live, store, Config::default(), Aircon::new(None), 60),
            control: Control::Off,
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

        // No weather service is chosen, and none is asked.
        let res = app.clone().oneshot(get("/api/weather")).await.unwrap();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["enabled"], false);
        assert!(v["outdoor"].is_null());

        for (uri, status) in [("/figures/cool.webp", 200), ("/figures/none.webp", 404)] {
            let res = app.clone().oneshot(get(uri)).await.unwrap();
            assert_eq!(res.status(), status, "{uri}");
            let image = res.headers().get("content-type");
            assert_eq!(image.is_some_and(|t| t == "image/webp"), status == 200);
        }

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
                svc: Service::new(
                    Live::new(BTreeMap::new(), false),
                    Arc::new(futures_lite_block(Store::open("sqlite::memory:"))),
                    Config::default(),
                    // Nothing listens there: a request that passes the checks gets 502.
                    Aircon::new(Some("http://127.0.0.1:9".into())),
                    60,
                ),
                control,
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

    /// Anybody who can open the page can read the config: it must not say
    /// where home is.
    #[tokio::test]
    async fn the_place_of_the_weather_stays_on_the_server() {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;

        let config = Config::parse(
            r#"{ "title": "Home", "weather": { "url": "http://127.0.0.1:1/key", "latitude": 59.91, "longitude": 10.75 } }"#,
        )
        .unwrap();
        let store = Arc::new(Store::open("sqlite::memory:").await.unwrap());
        let live = Live::new(BTreeMap::new(), true);
        let app = router(App {
            svc: Service::new(live, store, config, Aircon::new(None), 60),
            control: Control::Off,
        });
        for uri in ["/api/config", "/api/weather"] {
            let request = Request::get(uri).body(Body::empty()).unwrap();
            let res = app.clone().oneshot(request).await.unwrap();
            let body = axum::body::to_bytes(res.into_body(), 1 << 20)
                .await
                .unwrap();
            let text = String::from_utf8_lossy(&body);
            assert!(
                !text.contains("59.91") && !text.contains("127.0.0.1"),
                "{uri}: {text}"
            );
            assert!(
                uri != "/api/weather" || text.contains("\"enabled\":true"),
                "{text}"
            );
        }
    }
}
