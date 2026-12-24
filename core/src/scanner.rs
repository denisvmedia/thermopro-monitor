//! Listens to the thermometers: through BlueZ on Linux, through
//! CoreBluetooth (with btleplug) on macOS and iOS.
//!
//! On Linux:
//!
//! The scanner starts an LE discovery with duplicate reports on, reads each
//! thermometer's manufacturer data when BlueZ reports the device, and then
//! removes the device from BlueZ's cache. BlueZ keeps one manufacturer data
//! entry per manufacturer ID, and the ThermoPro frame puts part of the
//! temperature in that ID, so a cached device collects entries and the newest
//! cannot be told apart (see `frame`). After the removal, the next
//! advertisement brings the device back with exactly one entry. The
//! When a chart requests recovery, the scanner yields discovery for one
//! short history connection and resumes it before scheduling another read.
//! The device being read stays in BlueZ's cache during the connection.
//!
//! Temtop air monitors do not advertise their readings. The chosen ones are
//! connected to every few minutes and asked, see `temtop`.
//!
//! With several adapters each has its own discovery. One at a time connects
//! while the others listen, see `radios`.

#[cfg(target_vendor = "apple")]
use std::collections::HashMap;
#[cfg(not(target_os = "linux"))]
use std::sync::Arc;
use std::sync::atomic::Ordering;
#[cfg(not(target_os = "linux"))]
use std::time::Duration;
#[cfg(target_vendor = "apple")]
use std::time::Instant;

#[cfg(not(target_os = "linux"))]
use crate::ingestion::Ingestion;
use crate::live::Live;
#[cfg(target_vendor = "apple")]
use crate::temtop::{self, Monitor, Visit};

mod adapters;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "linux", test))]
mod priority;
#[cfg(any(target_os = "linux", test))]
mod radios;
pub use adapters::Adapters;
#[cfg(target_os = "linux")]
pub use linux::{run, run_collector};

// On Apple systems a program sees no device addresses, so a sensor is known by the
// ID in its advertised name (see `frame::id_from_name`). btleplug collects the
// manufacturer data of a device, see `frame::Newest`, so its list of devices
// is cleared whenever one has two entries. The first scan asks for Bluetooth access: allow it for
// the terminal or the app that runs this program.
//
// iOS delivers advertisements only while the app is in front. `Live::rescan`
// starts the scan anew when it comes back.
#[cfg(target_vendor = "apple")]
pub async fn run(live: Arc<Live>, adapters: Adapters, memory: Option<Arc<Ingestion>>) {
    if !adapters.is_default() {
        tracing::warn!("--adapter is ignored: Apple systems have one radio for all programs");
    }
    loop {
        if let Err(e) = scan(&live, memory.as_ref()).await {
            tracing::error!("scanner: {e:#}");
        }
        live.scanning.store(false, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

#[cfg(target_vendor = "apple")]
async fn scan(live: &Arc<Live>, memory: Option<&Arc<Ingestion>>) -> anyhow::Result<()> {
    use btleplug::api::{
        Central, CentralEvent, CentralState, Manager as _, Peripheral, ScanFilter,
    };
    use btleplug::platform::Manager;
    use futures::StreamExt;

    let manager = Manager::new().await?;
    let central = manager
        .adapters()
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("no Bluetooth adapter"))?;
    let mut events = central.events().await?;
    central.start_scan(ScanFilter::default()).await?;
    tracing::info!("scanning with CoreBluetooth");
    // Thermometers in range, for the task that reads their memory. While it
    // is busy with one, what does not fit is dropped: they send again.
    let (seen, heard) = tokio::sync::mpsc::channel(32);
    // Held during a connection: clearing the devices would end it.
    let connection = Arc::new(tokio::sync::Mutex::new(()));
    let mut newest: HashMap<_, crate::frame::Newest> = HashMap::new();
    // The same for the air monitors. One place: they are asked rarely.
    let (in_range, monitors) = tokio::sync::mpsc::channel(1);
    let _asking = AbortOnDrop(tokio::spawn(ask_monitors(
        live.clone(),
        central.clone(),
        connection.clone(),
        memory.cloned(),
        monitors,
    )));
    let _reading = memory.map(|m| {
        AbortOnDrop(tokio::spawn(fill(
            live.clone(),
            m.clone(),
            central.clone(),
            connection.clone(),
            heard,
        )))
    });
    loop {
        let event = tokio::select! {
            event = events.next() => match event {
                Some(event) => event,
                None => break,
            },
            () = live.rescan.notified() => {
                central.stop_scan().await?;
                central.start_scan(ScanFilter::default()).await?;
                newest.clear();
                live.history_rescan.notify_one();
                tracing::debug!("scanning again");
                continue;
            }
        };
        let (id, data) = match event {
            CentralEvent::StateUpdate(state) => {
                let on = state == CentralState::PoweredOn;
                live.scanning.store(on, Ordering::Relaxed);
                if on {
                    live.history_rescan.notify_one();
                } else {
                    tracing::warn!("Bluetooth is {state:?}");
                }
                continue;
            }
            CentralEvent::ManufacturerDataAdvertisement {
                id,
                manufacturer_data,
            } => (id, manufacturer_data),
            // An air monitor sends no manufacturer data, only its name.
            CentralEvent::DeviceDiscovered(id) | CentralEvent::DeviceUpdated(id) => {
                if let Ok(p) = central.peripheral(&id).await
                    && let Ok(Some(props)) = p.properties().await
                    // After a connection the other name says only the model.
                    && let Some(monitor) = props
                        .advertisement_name
                        .as_deref()
                        .and_then(Monitor::from_name)
                    && live.note_air_monitor(&monitor.id(), crate::live::now())
                {
                    let _ = in_range.try_send((monitor, id));
                }
                continue;
            }
            _ => continue,
        };
        live.scanning.store(true, Ordering::Relaxed);
        let Ok(p) = central.peripheral(&id).await else {
            continue;
        };
        let Ok(Some(props)) = p.properties().await else {
            continue;
        };
        let name = props.local_name.unwrap_or_default();
        if !crate::frame::is_thermometer(&name) {
            continue;
        }
        let Some(sensor) = crate::frame::id_from_name(&name) else {
            tracing::debug!("no ID in the name {name:?}");
            continue;
        };
        let last = newest.entry(id.clone()).or_default().of(&data);
        if data.len() > 1
            && let Ok(_free) = connection.try_lock()
        {
            central.clear_peripherals().await?;
            newest.clear();
        }
        if let Some(f) = last.and_then(|l| crate::frame::decode(&l)) {
            live.hear(&sensor, f, props.rssi, crate::live::now());
            let supported = crate::memory::remembers(&name);
            live.note_history_supported(&sensor, supported);
            if supported && live.records(&sensor) {
                let _ = seen.try_send((sensor, id));
            }
        }
    }
    anyhow::bail!("Bluetooth events stopped")
}

#[cfg(target_vendor = "apple")]
struct AbortOnDrop(tokio::task::JoinHandle<()>);

#[cfg(target_vendor = "apple")]
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Asks the chosen air monitors for a reading when it is time. The
/// connection is as short as possible: a monitor takes only one.
#[cfg(target_vendor = "apple")]
async fn ask_monitors(
    live: Arc<Live>,
    central: btleplug::platform::Adapter,
    connection: Arc<tokio::sync::Mutex<()>>,
    memory: Option<Arc<Ingestion>>,
    mut in_range: tokio::sync::mpsc::Receiver<(Monitor, btleplug::platform::PeripheralId)>,
) {
    use btleplug::api::{Central, Peripheral};

    let mut schedule = temtop::Schedule::default();
    let mut away = live.away.subscribe();
    while let Some((monitor, id)) = in_range.recv().await {
        let sensor = monitor.id();
        let due = schedule.due(&live.temtop.borrow(), &sensor, Instant::now());
        if !due || *away.borrow() {
            continue;
        }
        let _connection = connection.lock().await;
        let Ok(p) = central.peripheral(&id).await else {
            continue;
        };
        let records = live.records(&sensor) && memory.as_ref().is_some_and(|m| m.takes_records());
        let mut visit = Visit::new(monitor, records);
        let ended = tokio::select! {
            biased;
            _ = away.wait_for(|a| *a) => None,
            ended = ask_monitor(&p, &mut visit) => Some(ended),
        };
        // Also takes back a connection that was never made.
        let _ = tokio::time::timeout(Duration::from_secs(5), p.disconnect()).await;
        let read = visit.reading.is_some();
        if read || ended.is_some() {
            schedule.finished(&sensor, read, Instant::now());
        }
        if let Some(Err(e)) = ended {
            let what = if read {
                "gave no stored records"
            } else {
                "was not read"
            };
            tracing::info!("air monitor {sensor} {what}: {e:#}");
        }
        if let Some(reading) = visit.reading {
            live.merge(reading);
        }
        if let Some(memory) = &memory
            && let Err(e) = memory.save_records(visit.records).await
        {
            tracing::warn!("stored records of {sensor} wait for the database: {e:#}");
        }
    }
}

#[cfg(target_vendor = "apple")]
async fn ask_monitor(p: &btleplug::platform::Peripheral, visit: &mut Visit) -> anyhow::Result<()> {
    use anyhow::Context;
    use btleplug::api::{Peripheral, WriteType};
    use futures::StreamExt;
    use tokio::time::timeout;

    let (notify, write) = connect(p, temtop::NOTIFY, temtop::WRITE).await?;
    // The advertisement that brought the monitor here may still have had none.
    visit.note_rssi(p.properties().await?.and_then(|props| props.rssi));
    let mut notifications = p.notifications().await?;
    timeout(Duration::from_secs(10), p.subscribe(&notify))
        .await
        .context("no notifications")??;
    let started = Instant::now();
    'questions: while let Some((request, tries)) = visit.question() {
        if visit.reading.is_some() && started.elapsed() > temtop::LONGEST_VISIT {
            break;
        }
        for _ in 0..tries {
            p.write(&write, &request, WriteType::WithoutResponse)
                .await?;
            let answer = timeout(temtop::ANSWER_TIME, async {
                while let Some(piece) = notifications.next().await {
                    if visit.answer(&piece.value, crate::live::now()) {
                        return true;
                    }
                }
                false
            });
            match answer.await {
                Ok(true) => continue 'questions,
                Ok(false) => anyhow::bail!("disconnected"),
                Err(_) => {}
            }
        }
        anyhow::bail!("no answer")
    }
    Ok(())
}

/// Fills the holes in the history from the thermometers' memory, one
/// thermometer at a time. It does what it can: a failure is only logged, the
/// hole stays, and it tries again later.
#[cfg(target_vendor = "apple")]
async fn fill(
    live: Arc<Live>,
    memory: Arc<Ingestion>,
    central: btleplug::platform::Adapter,
    connection: Arc<tokio::sync::Mutex<()>>,
    mut heard: tokio::sync::mpsc::Receiver<(String, btleplug::platform::PeripheralId)>,
) {
    use btleplug::api::{Central, Peripheral};

    let mut plan = crate::memory::Plan::default();
    let mut away = live.away.subscribe();
    let mut clock_updates = live.thermometer_clock_updates.subscribe();
    loop {
        if *away.borrow_and_update() {
            if away.wait_for(|a| !a).await.is_err() {
                return;
            }
            plan.awake();
        }
        let set_clock = *clock_updates.borrow();
        let (sensor, id) = tokio::select! {
            biased;
            _ = clock_updates.changed() => {
                plan = crate::memory::Plan::default();
                continue;
            },
            _ = away.changed() => continue,
            () = live.history_rescan.notified() => {
                plan.awake();
                continue;
            },
            next = heard.recv() => match next {
                Some(next) => next,
                None => return,
            },
        };
        let manual = live
            .take_clock_request(&sensor)
            .filter(|reply| !reply.is_closed());
        #[cfg(target_os = "macos")]
        let gaps = if manual.is_none() {
            memory.take_local_retry(&sensor, crate::live::now() as i64)
        } else {
            Vec::new()
        };
        #[cfg(target_os = "macos")]
        let syncing = !gaps.is_empty();
        #[cfg(not(target_os = "macos"))]
        let syncing = false;
        if manual.is_none() && !syncing && !plan.due(&sensor, crate::live::now()) {
            continue;
        }
        let _connection = connection.lock().await;
        let Ok(p) = central.peripheral(&id).await else {
            if let Some(reply) = manual {
                let _ = reply.send(Err(anyhow::anyhow!("The thermometer is out of range.")));
            }
            continue;
        };
        if let Some(reply) = manual {
            let result = tokio::select! {
                biased;
                _ = clock_updates.changed() => Err(anyhow::anyhow!("The automatic clock setting changed.")),
                _ = away.wait_for(|a| *a) => Err(anyhow::anyhow!("Clock update canceled while the app was inactive.")),
                result = set_clock_once(&p, &live, &sensor, &reply) => result,
            };
            let _ = tokio::time::timeout(Duration::from_secs(5), p.disconnect()).await;
            if result.is_ok() {
                plan.retry(&sensor);
            }
            let _ = reply.send(result);
            continue;
        }
        let day_first = plan.day_first(&sensor);
        let recovery = async {
            #[cfg(target_os = "macos")]
            if syncing {
                return fill_visible(&live, &memory, &sensor, &gaps, async |count| {
                    ask(&p, count, set_clock).await
                })
                .await;
            }
            fill_one(&live, &memory, &sensor, day_first, async |count| {
                ask(&p, count, set_clock).await
            })
            .await
        };
        let read = tokio::select! {
            biased;
            _ = clock_updates.changed() => {
                plan = crate::memory::Plan::default();
                None
            },
            _ = away.wait_for(|a| *a) => None,
            () = live.history_rescan.notified() => {
                plan.awake();
                None
            },
            read = recovery => Some(read),
        };
        let idle = matches!(read, Some(Ok(None)));
        #[cfg(target_os = "macos")]
        if syncing {
            let now = crate::live::now();
            let added = match read.as_ref() {
                Some(Ok(Some((added, _)))) => {
                    live.history_reads.fetch_add(1, Ordering::Relaxed);
                    plan.after_manual_read(&sensor, now);
                    Some(*added)
                }
                Some(Err(error)) => {
                    tracing::info!("{sensor}: manual history sync failed: {error:#}");
                    live.history_errors.fetch_add(1, Ordering::Relaxed);
                    plan.failed(&sensor, now);
                    None
                }
                _ => None,
            };
            if let Err(error) = memory
                .finish_local_retry(&sensor, added, &gaps, now as i64)
                .await
            {
                tracing::warn!("{sensor}: could not save the sync result: {error:#}");
            }
        }
        if let Some(read) = read
            && !syncing
        {
            finish_read(&live, &mut plan, &sensor, read);
        }
        if !idle {
            // Also takes back a connection that was never made.
            let _ = tokio::time::timeout(Duration::from_secs(5), p.disconnect()).await;
        }
    }
}

#[cfg(target_os = "macos")]
async fn fill_visible(
    live: &Live,
    memory: &Ingestion,
    sensor: &str,
    gaps: &[crate::history_view::Gap],
    ask: impl AsyncFnOnce(i64) -> anyhow::Result<History>,
) -> HistoryResult {
    let started = crate::live::now();
    let Some(oldest) = gaps.last() else {
        return Ok(None);
    };
    let count = oldest.minutes(started as i64);
    let mut progress = live.reading_history(sensor);
    let (records, asked) = ask(count).await?;
    anyhow::ensure!(
        !records.is_empty() && records.len() <= count as usize,
        "invalid history length"
    );
    let added = memory
        .local_visible_history(sensor, started, asked, &records, gaps)
        .await?;
    progress.finished(true);
    Ok(Some((added, true)))
}

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
type History = (Vec<Option<(f64, f64)>>, i64);

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
type HistoryResult = anyhow::Result<Option<(u64, bool)>>;

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
fn finish_read(live: &Live, plan: &mut crate::memory::Plan, sensor: &str, read: HistoryResult) {
    let now = crate::live::now();
    match read {
        Ok(None) => plan.nothing(sensor, now),
        Ok(Some((added, covered))) => {
            live.history_reads.fetch_add(1, Ordering::Relaxed);
            tracing::info!("{sensor}: added {added} rows from its memory");
            plan.done(sensor, covered, now);
        }
        Err(e) => {
            live.history_errors.fetch_add(1, Ordering::Relaxed);
            tracing::info!("{sensor}: its memory was not read: {e:#}");
            plan.failed(sensor, now);
        }
    }
}

/// Reads what is missing of one thermometer. Returns how many rows were added and
/// whether that was all, or `None` when nothing is missing.
#[cfg(target_vendor = "apple")]
async fn fill_one(
    live: &Live,
    memory: &Ingestion,
    sensor: &str,
    day_first: bool,
    ask: impl AsyncFnOnce(i64) -> anyhow::Result<History>,
) -> HistoryResult {
    let started = crate::live::now();
    let Some(gap) = memory.gap(sensor, started as i64).await? else {
        return Ok(None);
    };
    let (count, _) = crate::memory::count(gap, started as i64, day_first);
    let mut progress = live.reading_history(sensor);
    let (records, asked) = ask(count).await?;
    anyhow::ensure!(
        records.len() <= count as usize,
        "thermometer returned too many slots"
    );
    anyhow::ensure!(!records.is_empty(), "thermometer returned no slots");
    let (added, covered) = memory
        .local_history(sensor, started, asked, &records, gap)
        .await?;
    progress.finished(covered);
    Ok(Some((added, covered)))
}

/// Connects, asks for the newest `count` records, and returns them with the
/// time of the request.
#[cfg(target_vendor = "apple")]
async fn ask(
    p: &btleplug::platform::Peripheral,
    count: i64,
    set_clock: bool,
) -> anyhow::Result<History> {
    use anyhow::Context;
    use btleplug::api::{Peripheral, WriteType};
    use futures::StreamExt;
    use tokio::time::{sleep, timeout};

    use crate::memory::{self, Answer};

    let (notify, write) = connect(p, crate::memory::NOTIFY, crate::memory::WRITE).await?;
    let mut notifications = p.notifications().await?;
    timeout(Duration::from_secs(10), p.subscribe(&notify))
        .await
        .context("no notifications")??;

    if set_clock {
        write_clock(p, &write).await?;
        sleep(Duration::from_secs(1)).await;
    }
    let asked = crate::live::now() as i64;
    for line in memory::request(local_clock()?, count) {
        p.write(&write, &line, WriteType::WithoutResponse).await?;
        sleep(Duration::from_millis(200)).await;
    }
    let mut answer = Answer::default();
    loop {
        let piece = timeout(Duration::from_secs(10), notifications.next())
            .await
            .context("the answer stopped")?
            .context("disconnected")?;
        if piece.uuid == notify.uuid && answer.push(&piece.value) {
            break;
        }
    }
    let records = answer.records().context("a damaged answer")?;
    Ok((records, asked))
}

#[cfg(target_vendor = "apple")]
async fn connect(
    p: &btleplug::platform::Peripheral,
    notify: &str,
    write: &str,
) -> anyhow::Result<(btleplug::api::Characteristic, btleplug::api::Characteristic)> {
    use anyhow::Context;
    use btleplug::api::Peripheral;
    use tokio::time::timeout;

    // It needs an advertisement to connect, and many get lost.
    timeout(Duration::from_secs(45), p.connect())
        .await
        .context("no connection")??;
    timeout(Duration::from_secs(15), p.discover_services())
        .await
        .context("no services")??;
    let chars = p.characteristics();
    let find = |uuid: &str| {
        chars
            .iter()
            .find(|c| c.uuid.to_string() == uuid)
            .cloned()
            .with_context(|| format!("no characteristic {uuid}"))
    };
    Ok((find(notify)?, find(write)?))
}

#[cfg(target_vendor = "apple")]
fn local_clock() -> anyhow::Result<crate::memory::Clock> {
    use anyhow::Context;
    crate::memory::Clock::local(crate::live::now() as i64).context("no local time")
}

#[cfg(target_vendor = "apple")]
async fn write_clock(
    p: &btleplug::platform::Peripheral,
    write: &btleplug::api::Characteristic,
) -> anyhow::Result<()> {
    use anyhow::Context;
    use btleplug::api::{Peripheral, WriteType};
    let bytes = crate::memory::set_clock(local_clock()?);
    tokio::time::timeout(
        Duration::from_secs(5),
        p.write(write, &bytes, WriteType::WithoutResponse),
    )
    .await
    .context("clock write timed out")??;
    Ok(())
}

#[cfg(target_vendor = "apple")]
async fn set_clock_once(
    p: &btleplug::platform::Peripheral,
    live: &Live,
    sensor: &str,
    reply: &crate::live::ClockReply,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        !reply.is_closed() && live.can_set_clock_once(sensor),
        "The manual clock update expired or the setting changed."
    );
    let (_, write) = connect(p, crate::memory::NOTIFY, crate::memory::WRITE).await?;
    anyhow::ensure!(
        !reply.is_closed() && live.can_set_clock_once(sensor),
        "The manual clock update expired or the setting changed."
    );
    write_clock(p, &write).await
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
pub async fn run(_live: Arc<Live>, _adapters: Adapters, _memory: Option<Arc<Ingestion>>) {
    let _ = (Ordering::Relaxed, Duration::ZERO);
    tracing::warn!(
        "Bluetooth scanning needs Linux with BlueZ, macOS or iOS; serving stored data only"
    );
    std::future::pending::<()>().await;
}
