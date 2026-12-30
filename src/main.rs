//! thermopro-monitor: reads ThermoPro Bluetooth thermometers through BlueZ,
//! keeps their history in a database and serves a page with a floor plan, a
//! JSON API and Prometheus metrics. Optionally shows and controls air
//! conditioners through a separate service.

mod collector_api;
mod server;

use thermopro_core::{config, scanner::Adapters, service, temtop};

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Parser;

#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Where to keep the history: sqlite://PATH, postgres://..., or duckdb://PATH
    /// (with the duckdb feature). "none" keeps no history: a scanner that
    /// only feeds another instance.
    #[arg(long, env = "THERMOPRO_DATABASE_URL")]
    database_url: Option<String>,

    /// Run a Bluetooth collector and deliver readings to this server URL.
    #[arg(long, env = "THERMOPRO_COLLECTOR_SERVER")]
    collector_server: Option<String>,

    /// Private address for the server's collector API. Requires --scanner none.
    #[arg(long, env = "THERMOPRO_COLLECTOR_LISTEN")]
    collector_listen: Option<String>,

    /// Stable collector identity, configured on both the collector and server.
    #[arg(long, env = "THERMOPRO_COLLECTOR_ID")]
    collector_id: Option<String>,

    /// Shared collector credential. Supply it through the environment.
    #[arg(long, env = "THERMOPRO_COLLECTOR_TOKEN", hide_env_values = true)]
    collector_token: Option<String>,

    /// Collector-only SQLite outbox file on persistent storage.
    #[arg(long, env = "THERMOPRO_COLLECTOR_SPOOL")]
    collector_spool: Option<PathBuf>,

    /// Optional host socket that resets the Linux collector's Bluetooth controller.
    #[arg(
        long,
        env = "THERMOPRO_CONTROLLER_RECOVERY_SOCKET",
        requires = "collector_server"
    )]
    controller_recovery_socket: Option<PathBuf>,

    /// A JSON file with the sensors' names and optionally a floor plan
    /// (see examples/config.json).
    #[arg(long, env = "THERMOPRO_CONFIG")]
    config: Option<PathBuf>,

    /// Record only the sensors in the config file.
    #[arg(long, env = "THERMOPRO_KNOWN_ONLY")]
    known_only: bool,

    /// Where the readings come from: "local" (this host's Bluetooth), the
    /// URL of another instance's metrics port, or "none".
    #[arg(long, env = "THERMOPRO_SCANNER", default_value = "local")]
    scanner: String,

    /// Skip reads of stored history from thermometers on the local radio.
    #[arg(long, env = "THERMOPRO_NO_THERMOMETER_HISTORY")]
    no_thermometer_history: bool,

    /// Set supported thermometers' clocks before reading stored history.
    #[arg(long, env = "THERMOPRO_SYNC_THERMOMETER_CLOCKS")]
    sync_thermometer_clocks: bool,

    /// A Temtop C1+ air monitor to read, by the last four digits of its serial
    /// number. Repeat it, or separate them with commas. The scanner connects to
    /// it for a few seconds, and its phone app cannot connect meanwhile.
    #[arg(
        long,
        env = "THERMOPRO_TEMTOP",
        value_name = "ID",
        value_delimiter = ','
    )]
    temtop: Vec<String>,

    /// Seconds between two readings of a Temtop, 60 to 480.
    #[arg(long, env = "THERMOPRO_TEMTOP_INTERVAL", default_value_t = 300)]
    temtop_interval: u64,

    /// The Bluetooth adapters on Linux, such as hci0, by name or address, or
    /// "all"; default: BlueZ's default adapter.
    #[arg(
        long,
        env = "THERMOPRO_ADAPTER",
        value_name = "NAME",
        value_delimiter = ','
    )]
    adapter: Vec<String>,

    /// Of several adapters, those that connect to devices, for history and air
    /// monitors. The others only listen. Default: all of them.
    #[arg(
        long,
        env = "THERMOPRO_CONNECT_ADAPTER",
        value_name = "NAME",
        value_delimiter = ','
    )]
    connect_adapter: Vec<String>,

    /// The adapter that the controller recovery socket resets, when several
    /// connect to devices. Default: the only --connect-adapter.
    #[arg(long, env = "THERMOPRO_RECOVERY_ADAPTER", value_name = "NAME")]
    recovery_adapter: Option<String>,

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
    if std::env::var_os("THERMOPRO_HISTORY_DATABASE_URL").is_some() {
        bail!("THERMOPRO_HISTORY_DATABASE_URL was removed. Use the private collector API.");
    }
    if args.collector_server.is_some() {
        return run_collector(args).await;
    }
    let database_url = args
        .database_url
        .as_deref()
        .unwrap_or("sqlite://thermopro.db");
    if args.collector_listen.is_some() {
        anyhow::ensure!(
            args.scanner == "none" && database_url != "none",
            "the collector API requires --scanner none and a main database"
        );
        collector_credentials(&args)?;
    } else {
        anyhow::ensure!(
            args.collector_id.is_none() && args.collector_token.is_none(),
            "collector credentials require --collector-listen or --collector-server"
        );
    }
    anyhow::ensure!(
        args.collector_spool.is_none(),
        "--collector-spool requires --collector-server"
    );

    let temtop = temtop_options(&args)?;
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

    let svc = service::Service::start(service::Options {
        database_url: database_url.to_owned(),
        config,
        known_only: args.known_only,
        scanner: args.scanner.clone(),
        adapters: Adapters::new(args.adapter.clone(), args.connect_adapter.clone())?,
        no_thermometer_history: args.no_thermometer_history,
        sync_thermometer_clocks: args.sync_thermometer_clocks,
        temtop,
        aircon_url: args.aircon_url.clone(),
        interval: args.interval,
    })
    .await?;
    let collector_listener = if let Some(addr) = &args.collector_listen {
        let (id, token) = collector_credentials(&args)?;
        let router = collector_api::router(svc.ingestion.clone(), id, token)?;
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .with_context(|| format!("listening for collectors on {addr}"))?;
        tracing::info!("collector API on {addr}");
        Some((listener, router))
    } else {
        None
    };
    let app = server::App { svc, control };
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
    let public = axum::serve(listener, server::router(app)).with_graceful_shutdown(shutdown());
    if let Some((listener, router)) = collector_listener {
        tokio::try_join!(
            public,
            axum::serve(listener, router).with_graceful_shutdown(shutdown())
        )?;
    } else {
        public.await?;
    }
    Ok(())
}

fn temtop_options(args: &Args) -> Result<temtop::Options> {
    let every = std::time::Duration::from_secs(args.temtop_interval);
    temtop::Options::new(&args.temtop, every)
}

fn collector_credentials(args: &Args) -> Result<(String, String)> {
    let id = args
        .collector_id
        .clone()
        .context("--collector-id is required")?;
    let token = args
        .collector_token
        .clone()
        .context("THERMOPRO_COLLECTOR_TOKEN is required")?;
    anyhow::ensure!(
        thermopro_core::collector::valid_identity(&id),
        "invalid collector identity"
    );
    anyhow::ensure!(
        thermopro_core::collector::valid_token(&token),
        "collector token must be at least 32 visible ASCII characters"
    );
    Ok((id, token))
}

#[cfg(target_os = "linux")]
async fn run_collector(args: Args) -> Result<()> {
    anyhow::ensure!(
        args.collector_listen.is_none()
            && args.scanner == "local"
            && args.database_url.as_deref().is_none_or(|url| url == "none"),
        "collector mode uses a local adapter and its own spool"
    );
    let (id, token) = collector_credentials(&args)?;
    let temtop = temtop_options(&args)?;
    let adapters =
        Adapters::new(args.adapter, args.connect_adapter)?.with_recovery(args.recovery_adapter)?;
    if args.controller_recovery_socket.is_some() {
        adapters.controller_recovery_adapter()?;
    }
    let spool = args
        .collector_spool
        .as_deref()
        .context("--collector-spool is required")?;
    let url = args
        .collector_server
        .as_deref()
        .context("--collector-server is required")?;
    let collector = thermopro_core::collector::Collector::open(url, id, token, spool).await?;
    let listener = if let Some(addr) = &args.metrics_listen {
        Some(tokio::net::TcpListener::bind(addr).await?)
    } else {
        None
    };
    collector.start();
    tokio::spawn(thermopro_core::scanner::run_collector(
        collector.clone(),
        adapters,
        !args.no_thermometer_history,
        args.sync_thermometer_clocks,
        temtop,
        args.controller_recovery_socket,
    ));
    if let Some(listener) = listener {
        axum::serve(listener, collector_api::metrics(collector))
            .with_graceful_shutdown(shutdown())
            .await?;
    } else {
        shutdown().await;
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
async fn run_collector(_args: Args) -> Result<()> {
    bail!("split Bluetooth collector mode requires Linux with BlueZ")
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
