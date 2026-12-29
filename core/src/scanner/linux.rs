use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use anyhow::{Context, bail};
use bluer::gatt::WriteOp;
use bluer::gatt::remote::{Characteristic, CharacteristicWriteRequest};
use bluer::{
    Adapter, AdapterEvent, Address, Device, DiscoveryFilter, DiscoveryTransport, Session, Uuid,
};
use futures::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio::time::{Duration, interval, sleep, timeout};

use super::{Adapters, History, HistoryResult, finish_read, priority::LiveFirst, radios::Radios};
use crate::collector::Collector;
use crate::history_view::Gap;
use crate::ingestion::{Assignment, Ingestion, Model, Report};
use crate::model::Reading;
use crate::temtop::{self, Monitor, Visit};
use crate::{frame, live, memory};

const PREPARED_TARGET_HOLD: Duration = Duration::from_secs(6);
/// While the scan is paused for one air monitor, the others that are due this
/// soon are asked too: one pause and one controller reset serve them all.
const ASK_TOGETHER: Duration = Duration::from_secs(30);
/// No further monitor is asked in a pause that has lasted this long.
const LONGEST_PAUSE: Duration = Duration::from_secs(20);

/// How long all adapters listen before it is clear which one hears an air
/// monitor best.
const COMPARE_SIGNALS: Duration = Duration::from_secs(10);
/// How often to look for adapters that were plugged in.
const NEW_ADAPTERS: Duration = Duration::from_secs(15);

pub async fn run(live: Arc<live::Live>, adapters: Adapters, memory: Option<Arc<Ingestion>>) {
    run_radios(live, adapters, memory, None, None).await;
}

pub async fn run_collector(
    collector: Arc<Collector>,
    adapters: Adapters,
    history: bool,
    set_clock: bool,
    monitors: temtop::Options,
    recovery_socket: Option<PathBuf>,
) {
    let live = Arc::new(live::Live::default());
    live.thermometer_clock_updates.send_replace(set_clock);
    live.temtop.send_replace(monitors);
    run_radios(
        live,
        adapters,
        None,
        Some((collector, history)),
        recovery_socket,
    )
    .await;
}

async fn run_radios(
    live: Arc<live::Live>,
    adapters: Adapters,
    memory: Option<Arc<Ingestion>>,
    collector: Option<(Arc<Collector>, bool)>,
    recovery_socket: Option<PathBuf>,
) {
    let shared = Arc::new(Shared::default());
    let mut running = JoinSet::new();
    let mut start = |adapter: Option<String>| {
        let recovery = recovery_socket.as_ref().and_then(|socket| {
            let selected = adapters.controller_recovery_adapter().ok()?;
            (adapter.as_deref() == selected).then(|| ControllerRecovery {
                socket: socket.clone(),
                ready: None,
                failed: false,
            })
        });
        let radio = Radio {
            index: running.len(),
            adapter,
            adapters: adapters.clone(),
            live: live.clone(),
            memory: memory.clone(),
            collector: collector.clone(),
            shared: shared.clone(),
            health: LiveFirst::new(Instant::now()),
            known: HashMap::new(),
            looked_for_leftovers: false,
            recovery,
        };
        running.spawn(radio.run());
    };
    match adapters.named() {
        Some([]) => start(None),
        Some(names) => names.iter().for_each(|name| start(Some(name.clone()))),
        // An adapter that is gone keeps its radio, which waits for its return.
        None => {
            let mut seen = HashSet::new();
            loop {
                match adapter_names().await {
                    Ok(names) => {
                        for name in names {
                            if seen.insert(name.clone()) {
                                start(Some(name));
                            }
                        }
                    }
                    Err(error) => tracing::debug!("looking for adapters: {error}"),
                }
                sleep(NEW_ADAPTERS).await;
            }
        }
    }
    while running.join_next().await.is_some() {}
}

async fn adapter_names() -> bluer::Result<Vec<String>> {
    Session::new().await?.adapter_names().await
}

/// What the radios have in common.
#[derive(Default)]
struct Shared {
    radios: Radios,
    /// Held during a connection: the other radios listen meanwhile.
    jobs: Arc<Mutex<Jobs>>,
}

/// What to connect for.
#[derive(Default)]
struct Jobs {
    plan: memory::Plan,
    schedule: temtop::Schedule,
}

/// One Bluetooth adapter.
struct Radio {
    index: usize,
    /// Its name or address, or BlueZ's default one.
    adapter: Option<String>,
    adapters: Adapters,
    live: Arc<live::Live>,
    memory: Option<Arc<Ingestion>>,
    collector: Option<(Arc<Collector>, bool)>,
    shared: Arc<Shared>,
    health: LiveFirst,
    /// The air monitors by address: after a connection BlueZ may know only
    /// the model's name.
    known: HashMap<Address, Monitor>,
    looked_for_leftovers: bool,
    recovery: Option<ControllerRecovery>,
}

impl Radio {
    async fn run(mut self) {
        let mut trouble = String::new();
        loop {
            let started = Instant::now();
            let ended = self.scan().await;
            self.listens(false);
            if let Err(e) = ended {
                let e = format!("{e:#}");
                // Say it once while an adapter is away or off.
                if e != trouble || started.elapsed() > Duration::from_secs(60) {
                    let adapter = self.adapter.as_deref().unwrap_or("the default adapter");
                    tracing::error!("scanner on {adapter}: {e}");
                    trouble = e;
                }
                // bluetoothd restarts, the adapter resets or powers off: try again.
                sleep(Duration::from_secs(15)).await;
            }
        }
    }

    /// Says whether this radio scans.
    fn listens(&self, on: bool) {
        let any = self.shared.radios.scanning(self.index, on);
        self.live.scanning.store(any, Ordering::Relaxed);
        if let Some((collector, _)) = &self.collector {
            collector.set_adapter(any);
        }
    }

    /// Says that the scan stops for a connection.
    fn pause(&self) {
        if let Some((collector, _)) = &self.collector {
            collector.yield_history();
        }
        self.listens(false);
    }

    async fn open(&self, session: &Session) -> anyhow::Result<Adapter> {
        let Some(wanted) = &self.adapter else {
            return Ok(session.default_adapter().await?);
        };
        let Ok(address) = wanted.parse::<Address>() else {
            return Ok(session.adapter(wanted)?);
        };
        for name in session.adapter_names().await? {
            let adapter = session.adapter(&name)?;
            if adapter.address().await? == address {
                return Ok(adapter);
            }
        }
        bail!("no Bluetooth adapter has the address {address}")
    }

    /// The monitor in range that is due at `at`, has waited longest, and is
    /// best heard here.
    fn next_monitor(
        &self,
        schedule: &temtop::Schedule,
        in_range: &HashMap<Address, Device>,
        at: Instant,
    ) -> Option<(Monitor, Device)> {
        let options = self.live.temtop.borrow();
        let now = Instant::now();
        in_range
            .iter()
            .filter_map(|(address, device)| Some((*self.known.get(address)?, device)))
            .filter(|(monitor, _)| {
                let id = monitor.id();
                schedule.due(&options, &id, at)
                    && self.shared.radios.connects_best(self.index, &id, now)
            })
            .min_by_key(|(monitor, _)| schedule.asked(&monitor.id()))
            .map(|(monitor, device)| (monitor, device.clone()))
    }
}

enum Work {
    Local(Gap),
    Remote { job: Assignment, prepared: bool },
}

struct ControllerRecovery {
    socket: PathBuf,
    ready: Option<Assignment>,
    /// The last reset failed. The controller may hear nothing after the
    /// connection before it, and then no read comes to reset it again.
    failed: bool,
}

impl ControllerRecovery {
    async fn reset(&mut self) -> anyhow::Result<()> {
        let result = self.ask().await;
        self.failed = result.is_err();
        result
    }

    async fn ask(&self) -> anyhow::Result<()> {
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

impl Radio {
    async fn scan(&mut self) -> anyhow::Result<()> {
        let session = Session::new().await?;
        let adapter = self.open(&session).await?;
        if !adapter.is_powered().await? {
            bail!("adapter {} is powered off", adapter.name());
        }
        if !self.shared.radios.take(self.index, adapter.name()) {
            bail!("adapter {} is already in use", adapter.name());
        }
        let address = adapter.address().await?.to_string();
        let connects = self.adapters.connects(adapter.name(), &address);
        adapter
            .set_discovery_filter(DiscoveryFilter {
                transport: DiscoveryTransport::Le,
                duplicate_data: true,
                ..Default::default()
            })
            .await?;
        if !std::mem::replace(&mut self.looked_for_leftovers, true)
            && let Err(error) = drop_leftovers(&adapter).await
        {
            tracing::warn!("looking for connections of an earlier run: {error}");
        }
        let mut events = adapter.discover_devices().await?;
        let started = Instant::now();
        self.health.started(started);
        self.listens(true);
        tracing::info!("scanning on {}", adapter.name());

        let mut watch_live = interval(Duration::from_secs(2));
        let mut prepared_target: Option<(Device, Instant)> = None;
        let mut in_range: HashMap<Address, Device> = HashMap::new();
        loop {
            let event = tokio::select! {
                event = events.next() => match event {
                    Some(event) => event,
                    // Some controllers end a discovery half a minute after a
                    // connection. Start another one at once, unless that does
                    // not help.
                    None if started.elapsed() > Duration::from_secs(10) => {
                        tracing::debug!("discovery stopped; starting it again");
                        return Ok(());
                    }
                    None => bail!("discovery stopped"),
                },
                _ = watch_live.tick() => {
                    let now = Instant::now();
                    if let Some((collector, _)) = &self.collector
                        && let Some(recovery) = &mut self.recovery
                        && recovery.ready.as_ref().is_some_and(|job| !job.can_start(live::now() as i64))
                        && let Some(job) = recovery.ready.take()
                    {
                        let report = if job.accepts_deferred { Report::Deferred } else { Report::Failed };
                        tracing::info!(sensor = %job.sensor, "waiting for fresh advertisements took the remaining history time");
                        collector.finish(job, report).await;
                        self.health.finished(now);
                    }
                    if prepared_target.as_ref().is_some_and(|(_, heard)| {
                        now.duration_since(*heard) >= PREPARED_TARGET_HOLD
                            || self.recovery.as_ref().is_none_or(|state| state.ready.is_none())
                    }) && let Some((device, _)) = prepared_target.take() {
                        evict(&adapter, &device).await;
                    }
                    if self.health.stalled(now) {
                        self.health.yielded(now);
                        if self.recovery.as_ref().is_some_and(|state| state.failed) {
                            tracing::warn!("no recent thermometer advertisements on {} after a failed controller recovery; trying it again", adapter.name());
                            drop(events);
                            self.pause();
                            if let Some(recovery) = &mut self.recovery
                                && let Err(error) = recovery.reset().await
                            {
                                tracing::warn!("controller recovery failed: {error:#}");
                            }
                            return Ok(());
                        }
                        tracing::warn!("no recent thermometer advertisements on {}; restarting discovery", adapter.name());
                        return Ok(());
                    }
                    if !connects {
                        continue;
                    }
                    for (address, device) in &in_range {
                        if let Some(monitor) = self.known.get(address) {
                            let rssi = device.rssi().await.ok().flatten();
                            self.shared.radios.signal(self.index, &monitor.id(), rssi, now);
                        }
                    }
                    // A prepared history read has the radio reserved.
                    let reserved = self.recovery.as_ref().is_some_and(|state| state.ready.is_some());
                    // With another radio listening, the thermometers need no
                    // protection.
                    let may_pause = self.health.can_ask(now)
                        || started.elapsed() >= COMPARE_SIGNALS
                            && self.shared.radios.others_listen(self.index, now);
                    if reserved || !may_pause {
                        continue;
                    }
                    let Ok(mut jobs) = self.shared.jobs.clone().try_lock_owned() else {
                        continue;
                    };
                    let due = self.next_monitor(&jobs.schedule, &in_range, now);
                    let Some(due) = due else { continue };
                    drop(events);
                    self.pause();
                    self.visit(&adapter, due, &in_range, &mut jobs.schedule).await;
                    self.health.finished(Instant::now());
                    return Ok(());
                }
            };
            let address = match event {
                AdapterEvent::DeviceAdded(address) => address,
                AdapterEvent::DeviceRemoved(address) => {
                    in_range.remove(&address);
                    continue;
                }
                AdapterEvent::PropertyChanged(_) => continue,
            };
            let Ok(device) = adapter.device(address) else {
                continue;
            };
            let name = device.name().await.ok().flatten().unwrap_or_default();
            if let Some(monitor) = Monitor::from_name(&name) {
                self.known.insert(address, monitor);
            }
            let seen = Instant::now();
            if let Some(monitor) = self.known.get(&address) {
                self.shared.radios.heard(self.index, seen);
                if self.live.note_air_monitor(&monitor.id(), live::now()) {
                    in_range.insert(address, device);
                    continue;
                }
            }
            if name == temtop::CONNECTED_NAME && self.live.temtop.borrow().any() {
                // Another program was connected to it. Its next advertisement
                // brings the name back.
                evict(&adapter, &device).await;
                continue;
            }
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
            self.health.heard(&sensor, seen);
            let rssi = device.rssi().await.ok().flatten();
            let radios = &self.shared.radios;
            radios.heard(self.index, seen);
            let news = radios.delivers(self.index, &sensor, seen);
            // Taken only when this radio may connect, and none does already.
            let mut jobs = None;
            if connects {
                radios.signal(self.index, &sensor, rssi, seen);
                if radios.connects_best(self.index, &sensor, seen) {
                    jobs = self.shared.jobs.clone().try_lock_owned().ok();
                }
            }
            let ready = jobs.is_some() && self.health.can_read(seen);
            let mut read_deadline = None;
            let work = if let Some((collector, history)) = &self.collector {
                let model = Model::from_advertised_name(&name);
                let available = *history && model.has_history();
                if news {
                    collector
                        .observe(
                            Reading {
                                sensor: sensor.clone(),
                                name: sensor.clone(),
                                seen: now,
                                rssi,
                                temperature: reading.temperature,
                                humidity: reading.humidity,
                                co2: None,
                                battery: reading.battery,
                            },
                            model,
                            available && radios.reachable(&sensor, seen),
                        )
                        .await;
                }
                let radio_now = live::now() as i64;
                if available
                    && self.recovery.as_ref().is_some_and(|state| {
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
                let still_ready = match &self.recovery {
                    Some(recovery) => {
                        // The preparation already followed a full stable scan.
                        // Wait for every recently active peer to report again.
                        let prepared = recovery.ready.is_some();
                        read_deadline = self
                            .health
                            .protected_read_deadline(radio_now_monotonic, prepared);
                        (prepared && jobs.is_some() || ready) && read_deadline.is_some()
                    }
                    None => ready,
                };
                if still_ready {
                    match &mut self.recovery {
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
                if news {
                    self.live.hear(&text, reading, rssi, now);
                }
                let supported = memory::remembers(&name);
                self.live.note_history_supported(&sensor, supported);
                if ready
                    && supported
                    && self.live.records(&sensor)
                    && jobs
                        .as_ref()
                        .is_some_and(|jobs| jobs.plan.due(&sensor, now))
                {
                    self.memory
                        .as_ref()
                        .and_then(|m| m.visible_gap(&sensor, now as i64))
                        .map(Work::Local)
                } else {
                    None
                }
            };
            let (Some(work), Some(mut jobs)) = (work, jobs) else {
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
            self.pause();
            match work {
                Work::Local(gap) => {
                    let live = &self.live;
                    let m = self
                        .memory
                        .as_ref()
                        .expect("local history requires local ingestion");
                    let result = read_visible(live, m, &sensor, &adapter, &device, gap).await;
                    self.shared
                        .radios
                        .connected(self.index, &sensor, result.is_ok());
                    finish_read(live, &mut jobs.plan, &sensor, result);
                }
                Work::Remote { job, prepared } => {
                    let (collector, _) = self
                        .collector
                        .as_ref()
                        .expect("remote history requires a collector");
                    if !prepared && let Some(recovery) = &mut self.recovery {
                        match recovery.reset().await {
                            Ok(()) => recovery.ready = Some(job),
                            Err(error) => {
                                tracing::warn!("controller preparation failed: {error:#}");
                                self.health.yielded(Instant::now());
                                collector.finish(job, Report::Failed).await;
                            }
                        }
                        return Ok(());
                    }
                    let set_clock = *self.live.thermometer_clock_updates.borrow();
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
                    let read = !matches!(report, Report::Failed);
                    self.shared.radios.connected(self.index, &sensor, read);
                    collector.finish(job, report).await;
                    if let Some(recovery) = &mut self.recovery {
                        if let Err(error) = recovery.reset().await {
                            tracing::warn!("controller recovery failed: {error:#}");
                            self.health.yielded(Instant::now());
                        }
                        self.health.finished(Instant::now());
                        return Ok(());
                    }
                }
            }
            self.health.finished(Instant::now());
            evict(&adapter, &device).await;
            return Ok(());
        }
    }

    /// Asks an air monitor, and the others that are due soon, while the scan
    /// is paused.
    async fn visit(
        &mut self,
        adapter: &Adapter,
        first: (Monitor, Device),
        in_range: &HashMap<Address, Device>,
        schedule: &mut temtop::Schedule,
    ) {
        let started = Instant::now();
        let mut asked = Vec::new();
        let mut due = Some(first);
        while let Some((monitor, device)) = due.take() {
            let sensor = monitor.id();
            let mut visit = Visit::new(monitor, self.takes_records(&sensor));
            let ended = ask(adapter, &device, &mut visit).await;
            asked.push(device);
            let read = visit.reading.is_some();
            schedule.finished(&sensor, read, Instant::now());
            self.shared.radios.connected(self.index, &sensor, read);
            if let Err(error) = ended {
                let what = if read {
                    "gave no stored records"
                } else {
                    "was not read"
                };
                tracing::info!("air monitor {sensor} {what}: {error:#}");
            }
            self.keep(&sensor, visit).await;
            if started.elapsed() < LONGEST_PAUSE {
                due = self.next_monitor(schedule, in_range, Instant::now() + ASK_TOGETHER);
            }
        }
        if let Some(recovery) = &mut self.recovery {
            if let Err(error) = recovery.reset().await {
                tracing::warn!("controller recovery failed: {error:#}");
                self.health.yielded(Instant::now());
            }
        } else {
            for device in &asked {
                evict(adapter, device).await;
            }
        }
    }

    fn takes_records(&self, sensor: &str) -> bool {
        match &self.collector {
            Some((collector, history)) => *history && collector.takes_records(),
            None => {
                self.live.records(sensor) && self.memory.as_ref().is_some_and(|m| m.takes_records())
            }
        }
    }

    /// Saves what an air monitor answered, also when the visit ended early.
    async fn keep(&self, sensor: &str, visit: Visit) {
        tracing::debug!(
            read = visit.reading.is_some(),
            records = visit.records.len(),
            "asked air monitor {sensor}"
        );
        if let Some((collector, _)) = &self.collector {
            if let Some(reading) = visit.reading {
                collector.observe(reading, Model::Unsupported, false).await;
            }
            if !visit.records.is_empty() {
                collector.save_records(visit.records).await;
            }
            return;
        }
        if let Some(reading) = visit.reading {
            self.live.merge(reading);
        }
        if let Some(memory) = &self.memory
            && let Err(error) = memory.save_records(visit.records).await
        {
            tracing::warn!("stored records of {sensor} wait for the database: {error:#}");
        }
    }
}

/// Connects to an air monitor and asks the questions of a visit.
async fn ask(adapter: &Adapter, device: &Device, visit: &mut Visit) -> anyhow::Result<()> {
    visit.note_rssi(device.rssi().await.ok().flatten());
    let started = Instant::now();
    // Another program may keep scanning. A connection still works then, and
    // unlike a history read there is no other way to get this reading.
    let _ = discovery_stopped(adapter).await;
    let attempt = async {
        let connect = async || {
            timeout(Duration::from_secs(14), device.connect())
                .await
                .context("the connection timed out")
        };
        // BlueZ sometimes aborts a connection at once, above all right after
        // another one that failed.
        if let Err(error) = connect().await? {
            tracing::debug!("connecting again after: {error}");
            sleep(Duration::from_millis(500)).await;
            connect().await?.context("connecting")?;
        }
        let (notify, write) = characteristics(device, temtop::NOTIFY, temtop::WRITE).await?;
        let notifications = timeout(Duration::from_secs(5), notify.notify())
            .await
            .context("no notifications")??;
        let mut notifications = std::pin::pin!(notifications);
        let command = CharacteristicWriteRequest {
            op_type: WriteOp::Command,
            ..Default::default()
        };
        'questions: while let Some((request, tries)) = visit.question() {
            // The rest of the records can wait. A connection that is cut
            // loses the ones on their way.
            if visit.reading.is_some() && started.elapsed() > temtop::LONGEST_VISIT {
                break;
            }
            for _ in 0..tries {
                write.write_ext(&request, &command).await?;
                let answer = timeout(temtop::ANSWER_TIME, async {
                    while let Some(piece) = notifications.next().await {
                        if visit.answer(&piece, live::now()) {
                            return true;
                        }
                    }
                    false
                });
                match answer.await {
                    Ok(true) => continue 'questions,
                    Ok(false) => bail!("disconnected"),
                    Err(_) => {}
                }
            }
            bail!("no answer")
        }
        Ok(())
    };
    let result = timeout(Duration::from_secs(20), attempt)
        .await
        .context("no answer in time")
        .and_then(|result| result);
    // Disconnect also cancels a Connect request still outstanding in BlueZ.
    let _ = timeout(Duration::from_secs(3), device.disconnect()).await;
    result
}

/// Releasing the stream asks BlueZ to stop discovery asynchronously. A
/// separate discovery client may keep it active; in that case don't connect.
async fn discovery_stopped(adapter: &Adapter) -> anyhow::Result<()> {
    timeout(Duration::from_secs(2), async {
        while adapter.is_discovering().await? {
            sleep(Duration::from_millis(50)).await;
        }
        Ok::<_, bluer::Error>(())
    })
    .await
    .context("Bluetooth discovery did not stop in time")??;
    Ok(())
}

async fn characteristics(
    device: &Device,
    notify: &str,
    write: &str,
) -> anyhow::Result<(Characteristic, Characteristic)> {
    let (notify, write): (Uuid, Uuid) = (notify.parse()?, write.parse()?);
    let (mut found_notify, mut found_write) = (None, None);
    for service in timeout(Duration::from_secs(15), device.services())
        .await
        .context("no services")??
    {
        for characteristic in service.characteristics().await? {
            let uuid = characteristic.uuid().await?;
            if uuid == notify {
                found_notify = Some(characteristic);
            } else if uuid == write {
                found_write = Some(characteristic);
            }
        }
    }
    Ok((
        found_notify.context("no notification characteristic")?,
        found_write.context("no command characteristic")?,
    ))
}

/// Ends connections that an earlier run of this program did not end. BlueZ
/// keeps them when a program stops, and a connected device cannot be heard by
/// anybody.
async fn drop_leftovers(adapter: &Adapter) -> bluer::Result<()> {
    for address in adapter.device_addresses().await? {
        let device = adapter.device(address)?;
        let name = device.name().await?.unwrap_or_default();
        if (name == temtop::CONNECTED_NAME || frame::is_thermometer(&name))
            && !device.is_paired().await?
            && device.is_connected().await?
        {
            tracing::info!("ending a connection of an earlier run with {name}");
            let _ = timeout(Duration::from_secs(3), device.disconnect()).await;
        }
    }
    Ok(())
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
    discovery_stopped(adapter).await?;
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
    let (notify, write) = characteristics(device, memory::NOTIFY, memory::WRITE).await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UnixListener;

    #[tokio::test]
    async fn remembers_a_failed_reset_until_one_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("recovery.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        // The host helper: it fails once, then resets.
        let helper = tokio::spawn(async move {
            for reply in [b"no\n", b"ok\n"] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = [0; 6];
                stream.read_exact(&mut request).await.unwrap();
                assert_eq!(&request, b"reset\n");
                stream.write_all(reply).await.unwrap();
            }
        });
        let mut recovery = ControllerRecovery {
            socket,
            ready: None,
            failed: false,
        };

        assert!(recovery.reset().await.is_err());
        assert!(recovery.failed);
        recovery.reset().await.unwrap();
        assert!(!recovery.failed);
        helper.await.unwrap();
    }

    #[tokio::test]
    async fn a_missing_helper_counts_as_a_failed_reset() {
        let dir = tempfile::tempdir().unwrap();
        let mut recovery = ControllerRecovery {
            socket: dir.path().join("recovery.sock"),
            ready: None,
            failed: false,
        };

        assert!(recovery.reset().await.is_err());
        assert!(recovery.failed);
    }
}
