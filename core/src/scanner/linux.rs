use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use anyhow::{Context, bail};
use bluer::{Adapter, AdapterEvent, Device, DiscoveryFilter, DiscoveryTransport, Session, Uuid};
use futures::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::time::{Duration, interval, sleep, timeout};

use super::{History, HistoryResult, finish_read, priority::LiveFirst};
use crate::collector::Collector;
use crate::history_view::Gap;
use crate::ingestion::{Assignment, Ingestion, Model, Report};
use crate::model::Reading;
use crate::{frame, live, memory};

const PREPARED_TARGET_HOLD: Duration = Duration::from_secs(6);

pub async fn run(live: Arc<live::Live>, adapter: Option<String>, memory: Option<Arc<Ingestion>>) {
    run_radio(live, adapter, memory, None, None).await;
}

pub async fn run_collector(
    collector: Arc<Collector>,
    adapter: Option<String>,
    history: bool,
    set_clock: bool,
    recovery_socket: Option<PathBuf>,
) {
    let live = Arc::new(live::Live::default());
    live.thermometer_clock_updates.send_replace(set_clock);
    run_radio(
        live,
        adapter,
        None,
        Some((collector, history)),
        recovery_socket,
    )
    .await;
}

async fn run_radio(
    live: Arc<live::Live>,
    adapter: Option<String>,
    memory: Option<Arc<Ingestion>>,
    collector: Option<(Arc<Collector>, bool)>,
    recovery_socket: Option<PathBuf>,
) {
    let mut health = LiveFirst::new(Instant::now());
    let mut plan = memory::Plan::default();
    let mut recovery = recovery_socket.map(|socket| ControllerRecovery {
        socket,
        ready: None,
    });
    loop {
        let restart = scan(
            &live,
            adapter.as_deref(),
            memory.as_ref(),
            collector.as_ref(),
            &mut health,
            &mut plan,
            recovery.as_mut(),
        )
        .await;
        live.scanning.store(false, Ordering::Relaxed);
        if let Some((collector, _)) = &collector {
            collector.set_adapter(false);
        }
        if let Err(e) = restart {
            tracing::error!("scanner: {e:#}");
            // bluetoothd restarts, the adapter resets or powers off: try again.
            sleep(Duration::from_secs(15)).await;
        }
    }
}

enum Work {
    Local(Gap),
    Remote { job: Assignment, prepared: bool },
}

struct ControllerRecovery {
    socket: PathBuf,
    ready: Option<Assignment>,
}

impl ControllerRecovery {
    async fn reset(&self) -> anyhow::Result<()> {
        timeout(Duration::from_secs(8), async {
            let mut socket = UnixStream::connect(&self.socket).await?;
            socket.write_all(b"reset\n").await?;
            let mut reply = [0; 3];
            socket.read_exact(&mut reply).await?;
            anyhow::ensure!(&reply == b"ok\n", "controller recovery returned an error");
            Ok(())
        })
        .await
        .context("controller recovery timed out")?
    }
}

async fn scan(
    live: &Arc<live::Live>,
    adapter: Option<&str>,
    memory: Option<&Arc<Ingestion>>,
    collector: Option<&(Arc<Collector>, bool)>,
    health: &mut LiveFirst,
    plan: &mut memory::Plan,
    mut recovery: Option<&mut ControllerRecovery>,
) -> anyhow::Result<()> {
    let session = Session::new().await?;
    let adapter = match adapter {
        Some(name) => session.adapter(name)?,
        None => session.default_adapter().await?,
    };
    if !adapter.is_powered().await? {
        bail!("adapter {} is powered off", adapter.name());
    }
    adapter
        .set_discovery_filter(DiscoveryFilter {
            transport: DiscoveryTransport::Le,
            duplicate_data: true,
            ..Default::default()
        })
        .await?;
    let mut events = adapter.discover_devices().await?;
    health.started(Instant::now());
    live.scanning.store(true, Ordering::Relaxed);
    if let Some((collector, _)) = collector {
        collector.set_adapter(true);
    }
    tracing::info!("scanning on {}", adapter.name());

    let mut watch_live = interval(Duration::from_secs(2));
    let mut prepared_target: Option<(Device, Instant)> = None;
    loop {
        let event = tokio::select! {
            event = events.next() => event.context("discovery stopped")?,
            _ = watch_live.tick() => {
                let now = Instant::now();
                if let Some((collector, _)) = collector
                    && let Some(recovery) = recovery.as_deref_mut()
                    && recovery.ready.as_ref().is_some_and(|job| !job.can_start(live::now() as i64))
                    && let Some(job) = recovery.ready.take()
                {
                    let report = if job.accepts_deferred { Report::Deferred } else { Report::Failed };
                    tracing::info!(sensor = %job.sensor, "waiting for fresh advertisements took the remaining history time");
                    collector.finish(job, report).await;
                    health.finished(now);
                }
                if prepared_target.as_ref().is_some_and(|(_, heard)| {
                    now.duration_since(*heard) >= PREPARED_TARGET_HOLD
                        || recovery.as_ref().is_none_or(|state| state.ready.is_none())
                }) && let Some((device, _)) = prepared_target.take() {
                    evict(&adapter, &device).await;
                }
                if health.stalled(now) {
                    tracing::warn!("no recent thermometer advertisements; restarting discovery");
                    health.yielded(now);
                    return Ok(());
                }
                continue;
            }
        };
        let AdapterEvent::DeviceAdded(address) = event else {
            continue;
        };
        let Ok(device) = adapter.device(address) else {
            continue;
        };
        let name = device.name().await.ok().flatten().unwrap_or_default();
        if !frame::is_thermometer(&name) {
            continue;
        }
        let data = device
            .manufacturer_data()
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        let Some(reading) = frame::decode(&data) else {
            evict(&adapter, &device).await;
            continue;
        };
        let text = address.to_string();
        let now = live::now();
        let sensor = frame::short_id(&text);
        let seen = Instant::now();
        health.heard(&sensor, seen);
        let ready = health.can_read(seen);
        let mut read_deadline = None;
        let rssi = device.rssi().await.ok().flatten();
        let work = if let Some((collector, history)) = collector {
            let model = Model::from_advertised_name(&name);
            let available = *history && model.has_history();
            collector
                .observe(
                    Reading {
                        sensor: sensor.clone(),
                        name: sensor.clone(),
                        seen: now,
                        rssi,
                        temperature: reading.temperature,
                        humidity: reading.humidity,
                        battery: reading.battery,
                    },
                    model,
                    available,
                )
                .await;
            let radio_now = live::now() as i64;
            if available
                && recovery.as_ref().is_some_and(|state| {
                    state.ready.as_ref().is_some_and(|job| {
                        job.sensor == sensor && job.model == model && job.can_start(radio_now)
                    })
                })
            {
                // Keep the recently heard target available to BlueZ while
                // the other thermometers report after the reset.
                prepared_target = Some((device.clone(), seen));
            }
            let radio_now_monotonic = Instant::now();
            let still_ready = match recovery.as_ref() {
                Some(recovery) => {
                    // The preparation already followed a full stable scan.
                    // Wait for every recently active peer to report again.
                    let prepared = recovery.ready.is_some();
                    read_deadline = health.protected_read_deadline(radio_now_monotonic, prepared);
                    (prepared || ready) && read_deadline.is_some()
                }
                None => ready,
            };
            if still_ready {
                match recovery.as_deref_mut() {
                    Some(state) if state.ready.is_some() => {
                        if prepared_target.as_ref().is_some_and(|(_, heard)| {
                            radio_now_monotonic.duration_since(*heard) < PREPARED_TARGET_HOLD
                        }) && state
                            .ready
                            .as_ref()
                            .is_some_and(|job| job.can_start(radio_now))
                        {
                            state.ready.take().map(|job| Work::Remote {
                                job,
                                prepared: true,
                            })
                        } else {
                            None
                        }
                    }
                    _ if available => {
                        collector
                            .take_assignment(&sensor, model, radio_now)
                            .map(|job| Work::Remote {
                                job,
                                prepared: false,
                            })
                    }
                    _ => None,
                }
            } else {
                None
            }
        } else {
            live.hear(&text, reading, rssi, now);
            let supported = memory::remembers(&name);
            live.note_history_supported(&sensor, supported);
            if ready && supported && live.records(&sensor) && plan.due(&sensor, now) {
                memory
                    .and_then(|m| m.visible_gap(&sensor, now as i64))
                    .map(Work::Local)
            } else {
                None
            }
        };
        let Some(work) = work else {
            if prepared_target
                .as_ref()
                .is_none_or(|(target, _)| target.address() != address)
            {
                evict(&adapter, &device).await;
            }
            continue;
        };

        // This radio can lose reception after a GATT connection overlaps LE
        // discovery. Time-share it, and give live samples a fresh cycle
        // before another short archive connection is allowed.
        drop(events);
        live.scanning.store(false, Ordering::Relaxed);
        if let Some((collector, _)) = collector {
            collector.yield_history();
            collector.set_adapter(false);
        }
        match work {
            Work::Local(gap) => {
                let m = memory.expect("local history requires local ingestion");
                let result = read_visible(live, m, &sensor, &adapter, &device, gap).await;
                finish_read(live, plan, &sensor, result);
            }
            Work::Remote { job, prepared } => {
                let (collector, _) = collector.expect("remote history requires a collector");
                if !prepared && let Some(recovery) = recovery.as_deref_mut() {
                    match recovery.reset().await {
                        Ok(()) => recovery.ready = Some(job),
                        Err(error) => {
                            tracing::warn!("controller preparation failed: {error:#}");
                            health.yielded(Instant::now());
                            collector.finish(job, Report::Failed).await;
                        }
                    }
                    return Ok(());
                }
                let set_clock = *live.thermometer_clock_updates.borrow();
                let target = if prepared {
                    &prepared_target
                        .as_ref()
                        .expect("prepared work has a target")
                        .0
                } else {
                    &device
                };
                let report = match read(&adapter, target, job.minutes, set_clock, read_deadline)
                    .await
                {
                    Ok((slots, asked_at)) if slots.len() <= job.minutes as usize => {
                        Report::Decoded { asked_at, slots }
                    }
                    Ok(_) => Report::Failed,
                    Err(error) => {
                        tracing::info!(sensor = %job.sensor, "collector history read failed: {error:#}");
                        Report::Failed
                    }
                };
                collector.finish(job, report).await;
                if let Some(recovery) = recovery {
                    if let Err(error) = recovery.reset().await {
                        tracing::warn!("controller recovery failed: {error:#}");
                        health.yielded(Instant::now());
                    }
                    health.finished(Instant::now());
                    return Ok(());
                }
            }
        }
        health.finished(Instant::now());
        evict(&adapter, &device).await;
        return Ok(());
    }
}

async fn evict(adapter: &Adapter, device: &Device) {
    if !device.is_paired().await.unwrap_or(true)
        && !device.is_connected().await.unwrap_or(true)
        && let Err(e) = adapter.remove_device(device.address()).await
    {
        tracing::debug!("remove {}: {e}", device.address());
    }
}

async fn read_visible(
    live: &live::Live,
    memory: &Ingestion,
    sensor: &str,
    adapter: &Adapter,
    device: &Device,
    gap: Gap,
) -> HistoryResult {
    let started = live::now();
    let minutes = gap.minutes(started as i64);
    let mut status = live.reading_history(sensor);
    let set_clock = *live.thermometer_clock_updates.borrow();
    let (slots, asked) = read(adapter, device, minutes, set_clock, None).await?;
    anyhow::ensure!(
        !slots.is_empty() && slots.len() <= minutes as usize,
        "invalid history length"
    );
    let added = memory
        .local_visible_history(sensor, started, asked, &slots, &[gap])
        .await?;
    status.finished(true);
    // Leave time for the chart to refresh before considering more of its span.
    Ok(Some((added, false)))
}

async fn read(
    adapter: &Adapter,
    device: &Device,
    count: i64,
    set_clock: bool,
    read_deadline: Option<Instant>,
) -> anyhow::Result<History> {
    // Releasing the stream asks BlueZ to stop discovery asynchronously. A
    // separate discovery client may keep it active; in that case don't read.
    timeout(Duration::from_secs(2), async {
        while adapter.is_discovering().await? {
            sleep(Duration::from_millis(50)).await;
        }
        Ok::<_, bluer::Error>(())
    })
    .await
    .context("Bluetooth discovery did not stop in time")??;
    if timeout(Duration::from_secs(2), device.is_connected())
        .await
        .context("checking connection")??
    {
        bail!("already connected")
    }
    let attempt = async {
        timeout(Duration::from_secs(14), device.connect())
            .await
            .context("thermometer connection timed out")?
            .context("connecting to the thermometer")?;
        transfer(device, count, set_clock).await
    };
    let disconnect_budget = Duration::from_secs(3);
    let mut budget = Duration::from_secs(20);
    if let Some(read_deadline) = read_deadline {
        budget = budget.min(
            read_deadline
                .saturating_duration_since(Instant::now())
                .saturating_sub(disconnect_budget),
        );
    }
    if budget.is_zero() {
        bail!("no radio time left after protecting fresh readings")
    }
    let result = timeout(budget, attempt)
        .await
        .context("history exceeded its radio time budget")
        .and_then(|result| result);
    // Disconnect also cancels a Connect request still outstanding in BlueZ.
    let _ = timeout(disconnect_budget, device.disconnect()).await;
    result
}

async fn transfer(device: &Device, count: i64, set_clock: bool) -> anyhow::Result<History> {
    let notify_uuid: Uuid = memory::NOTIFY.parse()?;
    let write_uuid: Uuid = memory::WRITE.parse()?;
    let mut notify = None;
    let mut write = None;
    for service in timeout(Duration::from_secs(15), device.services())
        .await
        .context("no services")??
    {
        for characteristic in service.characteristics().await? {
            let uuid = characteristic.uuid().await?;
            if uuid == notify_uuid {
                notify = Some(characteristic);
            } else if uuid == write_uuid {
                write = Some(characteristic);
            }
        }
    }
    let notify = notify.context("no history notification characteristic")?;
    let write = write.context("no history command characteristic")?;
    let notifications = timeout(Duration::from_secs(10), notify.notify())
        .await
        .context("no notifications")??;
    let mut notifications = std::pin::pin!(notifications);

    let clock = || memory::Clock::local(live::now() as i64).context("no local time");
    if set_clock {
        timeout(
            Duration::from_secs(5),
            write.write(&memory::set_clock(clock()?)),
        )
        .await
        .context("clock write timed out")??;
        sleep(Duration::from_secs(1)).await;
    }
    let asked = live::now() as i64;
    for line in memory::request(clock()?, count) {
        timeout(Duration::from_secs(5), write.write(&line))
            .await
            .context("history request timed out")??;
        sleep(Duration::from_millis(200)).await;
    }

    let mut answer = memory::Answer::default();
    loop {
        let piece = timeout(Duration::from_secs(10), notifications.next())
            .await
            .context("the answer stopped")?
            .context("disconnected")?;
        if answer.push(&piece) {
            return Ok((answer.records().context("a damaged answer")?, asked));
        }
    }
}
