use std::sync::Arc;

use axum::{
    Json, Router,
    body::{Body, to_bytes},
    extract::{DefaultBodyLimit, FromRequest, Request, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use subtle::ConstantTimeEq;
use thermopro_core::{
    collector::{valid_identity, valid_token},
    ingestion::{Ack, BODY_LIMIT, Ingestion, Jobs, Poll, Reject},
    live,
};

#[derive(Clone)]
struct Internal {
    ingestion: Arc<Ingestion>,
    identity: String,
    token: Arc<str>,
}

pub fn router(
    ingestion: Arc<Ingestion>,
    identity: String,
    token: String,
) -> anyhow::Result<Router> {
    anyhow::ensure!(valid_identity(&identity), "invalid collector identity");
    anyhow::ensure!(
        valid_token(&token),
        "collector token must be at least 32 visible ASCII characters"
    );
    Ok(Router::new()
        .route("/internal/collector/v1/batches", post(batches))
        .route("/internal/collector/v1/jobs", post(jobs))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .with_state(Internal {
            ingestion,
            identity,
            token: token.into(),
        }))
}

#[cfg(target_os = "linux")]
pub fn metrics(collector: Arc<thermopro_core::collector::Collector>) -> Router {
    use axum::routing::get;

    Router::new()
        .route("/healthz", get(|| async { "ok\n" }))
        .route(
            "/metrics",
            get(
                |State(collector): State<Arc<thermopro_core::collector::Collector>>| async move {
                    match collector.metrics().await {
                        Ok(metrics) => metrics.into_response(),
                        Err(error) => {
                            tracing::error!("collector metrics: {error:#}");
                            StatusCode::SERVICE_UNAVAILABLE.into_response()
                        }
                    }
                },
            ),
        )
        .with_state(collector)
}

fn authorized(headers: &HeaderMap, app: &Internal) -> bool {
    let identity = headers
        .get("x-thermopro-collector")
        .and_then(|h| h.to_str().ok());
    let credential = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.as_bytes().strip_prefix(b"Bearer "));
    identity == Some(app.identity.as_str())
        && credential.is_some_and(|token| bool::from(token.ct_eq(app.token.as_bytes())))
}

async fn jobs(State(app): State<Internal>, request: Request) -> Result<Json<Jobs>, Response> {
    if !authorized(request.headers(), &app) {
        return Err(StatusCode::UNAUTHORIZED.into_response());
    }
    let Json(poll) = Json::<Poll>::from_request(request, &app)
        .await
        .map_err(IntoResponse::into_response)?;
    app.ingestion
        .poll(&app.identity, poll, live::now() as i64)
        .await
        .map(Json)
        .map_err(rejection)
}

async fn batches(
    State(app): State<Internal>,
    request: Request<Body>,
) -> Result<Json<Ack>, Response> {
    if !authorized(request.headers(), &app) {
        return Err(StatusCode::UNAUTHORIZED.into_response());
    }
    let payload = to_bytes(request.into_body(), BODY_LIMIT)
        .await
        .map_err(|error| {
            if std::error::Error::source(&error)
                .is_some_and(|cause| cause.is::<http_body_util::LengthLimitError>())
            {
                StatusCode::PAYLOAD_TOO_LARGE.into_response()
            } else {
                StatusCode::SERVICE_UNAVAILABLE.into_response()
            }
        })?;
    app.ingestion
        .ingest(&app.identity, &payload, live::now() as i64)
        .await
        .map(Json)
        .map_err(rejection)
}

fn rejection(error: Reject) -> Response {
    match error {
        Reject::Invalid(reason) => (StatusCode::UNPROCESSABLE_ENTITY, reason).into_response(),
        Reject::Conflict(reason) => (StatusCode::CONFLICT, reason).into_response(),
        Reject::Storage(error) => {
            tracing::error!("collector ingestion: {error:#}");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use axum::{
        middleware::{self, Next},
        response::Response,
    };
    use thermopro_core::{
        aircon::Aircon,
        collector::Collector,
        ingestion::{Model, Report},
        live::Live,
        model::Reading,
        service::Service,
        store::Store,
    };
    use tower::ServiceExt;

    use super::*;
    use crate::server;

    const ID: &str = "test-radio";
    const TOKEN: &str = "a-test-only-credential-at-least-32-bytes";
    const SENSOR: &str = "A1B2";
    const INGEST: &str = "/internal/collector/v1/batches";

    #[tokio::test]
    async fn private_routes_require_auth_and_reject_oversized_batches() {
        let svc = Service::demo(0).await.unwrap();
        let private = router(svc.ingestion.clone(), ID.into(), TOKEN.into()).unwrap();
        let public = server::router(server::App {
            svc,
            control: server::Control::Off,
        });
        let send = |id: &str, token: &str, body| {
            Request::builder()
                .method("POST")
                .uri(INGEST)
                .header("x-thermopro-collector", id)
                .header("authorization", format!("Bearer {token}"))
                .body(body)
                .unwrap()
        };
        let empty = || Body::from("{}");
        assert_eq!(
            public
                .oneshot(send(ID, TOKEN, empty()))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            private
                .clone()
                .oneshot(send("another-radio", TOKEN, empty()))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            private
                .clone()
                .oneshot(send(ID, "wrong", empty()))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            private
                .oneshot(send(ID, TOKEN, Body::from(vec![b' '; BODY_LIMIT + 1])))
                .await
                .unwrap()
                .status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }

    #[tokio::test]
    async fn split_collector_replays_after_commit_and_recovers_through_public_api() {
        let dir = tempfile::tempdir().unwrap();
        let svc = Service::new(
            Live::new(BTreeMap::new(), false),
            Arc::new(Store::open("sqlite::memory:").await.unwrap()),
            Default::default(),
            Aircon::new(None),
            60,
        );
        let public = server::router(server::App {
            svc: svc.clone(),
            control: server::Control::Off,
        });
        let now = live::now() as i64;
        let visible = (now - 360, now - 120);
        let displayed = public.clone().oneshot(
            Request::builder()
                .uri(format!(
                    "/api/history?sensor={SENSOR}&from={}&to={now}&view=00000000000000000000000000000001&revision=1&visible_from={}&visible_to={}",
                    now - 600, visible.0, visible.1
                ))
                .body(Body::empty())
                .unwrap(),
        ).await.unwrap();
        assert_eq!(displayed.status(), StatusCode::OK);
        let private = router(svc.ingestion.clone(), ID.into(), TOKEN.into()).unwrap();
        let received = Arc::new(AtomicUsize::new(0));
        let lost_ack = {
            let received = received.clone();
            move |request: Request, next: Next| {
                let received = received.clone();
                async move {
                    let is_batch = request.uri().path() == INGEST;
                    let response: Response = next.run(request).await;
                    if is_batch
                        && response.status() == StatusCode::OK
                        && received.fetch_add(1, Ordering::SeqCst) == 0
                    {
                        StatusCode::SERVICE_UNAVAILABLE.into_response()
                    } else {
                        response
                    }
                }
            }
        };
        let private = private.layer(middleware::from_fn(lost_ack));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server_task =
            tokio::spawn(async move { axum::serve(listener, private).await.unwrap() });

        // Queue before starting the HTTP workers, then reopen the collector as after a restart.
        let spool = dir.path().join("collector.db");
        let first = Collector::open(&url, ID.into(), TOKEN.into(), &spool)
            .await
            .unwrap();
        let pending = Reading {
            sensor: SENSOR.into(),
            name: "Untrusted display name".into(),
            seen: live::now() - 180.0,
            temperature: 22.0,
            humidity: 55.0,
            co2: None,
            battery: Some(50),
            rssi: Some(-65),
        };
        first.observe(pending.clone(), Model::Tp358s, true).await;
        drop(first);
        let collector = Collector::open(&url, ID.into(), TOKEN.into(), &spool)
            .await
            .unwrap();
        collector.set_adapter(true);
        collector.start();
        collector
            .observe(
                Reading {
                    seen: live::now(),
                    ..pending.clone()
                },
                Model::Tp358s,
                true,
            )
            .await;

        let job = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                if let Some(job) =
                    collector.take_assignment(SENSOR, Model::Tp358s, live::now() as i64)
                {
                    break job;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        tokio::time::timeout(Duration::from_secs(8), async {
            let live = || svc.live_answer();
            while live().thermometer_history.get(SENSOR) != Some(&live::HistoryStatus::Reading) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let asked_at = live::now() as i64;
        let minutes = job.minutes;
        collector
            .finish(
                job,
                Report::Decoded {
                    asked_at,
                    slots: vec![Some((17.0, 60.0)); minutes as usize],
                },
            )
            .await;
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                if received.load(Ordering::SeqCst) >= 4
                    && collector
                        .metrics()
                        .await
                        .unwrap()
                        .contains("thermopro_collector_spool_messages 0\n")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let result = public
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/history?sensor={SENSOR}&from={}&to={}",
                        asked_at - 600,
                        asked_at + 1
                    ))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(result.status(), StatusCode::OK);
        let body = to_bytes(result.into_body(), BODY_LIMIT).await.unwrap();
        let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let points = answer["points"].as_array().unwrap();
        let ts = (pending.seen as i64) / 60 * 60;
        assert!(
            points
                .iter()
                .any(|p| p["ts"] == ts && p["temperature"] == 22.0)
        );
        assert!(points.iter().any(|p| p["temperature"] == 17.0));
        assert!(points.iter().filter(|p| p["temperature"] == 17.0).all(|p| {
            let ts = p["ts"].as_i64().unwrap();
            visible.0 <= ts && ts < visible.1
        }));
        server_task.abort();
    }
}
