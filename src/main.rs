//! thermopro-monitor: reads ThermoPro Bluetooth thermometers through BlueZ,
//! keeps their history in a database and serves a page with a floor plan, a
//! JSON API and Prometheus metrics. Optionally shows and controls air
//! conditioners through a separate service.

// Without a Bluetooth backend the decoder and the scanner side of Live go unused.
#![cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]

mod aircon;
mod config;
mod frame;
mod live;
mod model;
mod remote;
mod scanner;
mod server;
mod store;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Parser;

#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    /// Where to keep the history: sqlite://PATH, postgres://..., or duckdb://PATH
    /// (with the duckdb feature). "none" keeps no history: a scanner that
    /// only feeds another instance.
    #[arg(
        long,
        env = "THERMOPRO_DATABASE_URL",
        default_value = "sqlite://thermopro.db"
    )]
    database_url: String,

    /// A JSON file with the sensors' names and optionally a floor plan
    /// (see examples/config.json).
    #[arg(long, env = "THERMOPRO_CONFIG")]
    config: Option<PathBuf>,

    /// Record only the sensors in the config file.
    #[arg(long, env = "THERMOPRO_KNOWN_ONLY")]
    known_only: bool,

    /// Where the readings come from: "local" (this host's Bluetooth, Linux
    /// only), the URL of another instance's metrics port, or "none".
    #[arg(long, env = "THERMOPRO_SCANNER", default_value = "local")]
    scanner: String,

    /// The Bluetooth adapter, such as hci0; default: BlueZ's default adapter.
    #[arg(long, env = "THERMOPRO_ADAPTER")]
    adapter: Option<String>,

    /// The address of the page and the API.
    #[arg(long, env = "THERMOPRO_LISTEN", default_value = "0.0.0.0:8080")]
    listen: String,

    /// A second address for /metrics, /healthz and /api/live only, such as
    /// 0.0.0.0:9102, when the page sits behind a proxy on localhost.
    #[arg(long, env = "THERMOPRO_METRICS_LISTEN")]
    metrics_listen: Option<String>,

    /// The air conditioner service, such as http://aircon:8080.
    #[arg(long, env = "THERMOPRO_AIRCON_URL")]
    aircon_url: Option<String>,

    /// Who may change the air conditioners: "open" (anyone who opens the
    /// page), "header" (requests with --user-header, set by an
    /// authenticating proxy), or "off".
    #[arg(long, env = "THERMOPRO_CONTROL", default_value = "open")]
    control: String,

    /// The header an authenticating proxy sets for a signed-in user.
    #[arg(
        long,
        env = "THERMOPRO_USER_HEADER",
        default_value = "X-Forwarded-User"
    )]
    user_header: String,

    /// Where the page sends a user to sign in (--control header).
    #[arg(
        long,
        env = "THERMOPRO_SIGN_IN_URL",
        default_value = "/oauth2/start?rd=%2F"
    )]
    sign_in_url: String,

    /// What the page asks to learn whether the user is signed in: 2xx means
    /// yes (--control header). oauth2-proxy answers this one.
    #[arg(
        long,
        env = "THERMOPRO_USER_INFO_URL",
        default_value = "/oauth2/userinfo"
    )]
    user_info_url: String,

    /// Seconds between stored samples, at least 10.
    #[arg(long, env = "THERMOPRO_INTERVAL", default_value_t = 60, value_parser = clap::value_parser!(i64).range(10..))]
    interval: i64,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let args = Args::parse();

    let config = match &args.config {
        Some(path) => config::Config::load(path)?,
        None => Default::default(),
    };
    let control = match args.control.as_str() {
        "open" => server::Control::Open,
        "off" => server::Control::Off,
        "header" => server::Control::Header {
            name: args.user_header.to_ascii_lowercase(),
            sign_in: args.sign_in_url.clone(),
            user_info: args.user_info_url.clone(),
        },
        other => bail!("--control must be open, header or off, not {other:?}"),
    };

    let names = config.names();
    let store_url = if args.database_url == "none" {
        "sqlite::memory:"
    } else {
        args.database_url.as_str()
    };
    let store = Arc::new(
        store::Store::open(store_url)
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
        if args.database_url == "none" {
            "memory only"
        } else {
            store.kind()
        },
        names.len()
    );

    let live = live::Live::new(names, args.known_only);
    match args.scanner.as_str() {
        "local" => {
            tokio::spawn(scanner::run(live.clone(), args.adapter.clone()));
        }
        "none" => {}
        url if url.starts_with("http://") || url.starts_with("https://") => {
            tokio::spawn(remote::run(live.clone(), url.to_string()));
        }
        other => bail!("--scanner must be local, none or a URL, not {other:?}"),
    }
    let aircon = aircon::Aircon::new(args.aircon_url.clone());
    tokio::spawn(aircon::run(aircon.clone()));
    if args.database_url != "none" {
        tokio::spawn(sample_loop(
            live.clone(),
            store.clone(),
            aircon.clone(),
            args.interval,
        ));
    }

    let app = server::App {
        live,
        store,
        config: Arc::new(config),
        aircon,
        control,
        interval: args.interval,
    };
    if let Some(addr) = &args.metrics_listen {
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .with_context(|| format!("listening on {addr}"))?;
        tracing::info!("metrics on {addr}");
        let router = server::metrics_router(app.clone()).with_state(app.clone());
        tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(shutdown())
                .await
        });
    }
    let listener = tokio::net::TcpListener::bind(&args.listen)
        .await
        .with_context(|| format!("listening on {}", args.listen))?;
    tracing::info!("serving on {}", args.listen);
    axum::serve(listener, server::router(app))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

/// Writes one sample per heard sensor and per air conditioner at the end of
/// every interval.
async fn sample_loop(
    live: Arc<live::Live>,
    store: Arc<store::Store>,
    aircon: Arc<aircon::Aircon>,
    interval: i64,
) {
    loop {
        let now = live::now();
        let next = (now as i64 / interval + 1) * interval;
        // Just before the boundary, so the sample carries this interval's time.
        let wait = (next as f64 - now - 0.5).max(0.0);
        tokio::time::sleep(Duration::from_secs_f64(wait)).await;
        let t = live::now();
        let samples = live.samples(t, interval);
        if let Err(e) = store.put_samples(&samples).await {
            live.write_errors.fetch_add(1, Ordering::Relaxed);
            tracing::error!("writing {} samples: {e:#}", samples.len());
        }
        let ts = t as i64 - (t as i64).rem_euclid(interval);
        if let Err(e) = store.put_ac_samples(&aircon.samples(ts)).await {
            live.write_errors.fetch_add(1, Ordering::Relaxed);
            tracing::error!("writing air conditioner samples: {e:#}");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn shutdown() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("signal handler");
        tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
    }
    #[cfg(not(unix))]
    let _ = ctrl_c.await;
}
