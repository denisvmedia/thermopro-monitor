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
//! Thermometers are connected one at a time for history reads, see `memory`.
//! Only the device being read stays in BlueZ's cache during its connection.

#[cfg(target_vendor = "apple")]
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
#[cfg(not(target_os = "linux"))]
use std::time::Duration;

use crate::live::Live;
use crate::store::Store;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::run;

/// Where to put what the thermometers remember, see `memory`.
#[derive(Clone)]
pub struct Memory {
    pub store: Arc<Store>,
    /// Seconds between stored samples.
    pub interval: i64,
    /// A separate scanner may fill the shared store for its registered sensors only.
    pub only_stored_sensors: bool,
}

// On Apple systems a program sees no device addresses, so a sensor is known by the
// ID in its advertised name (see `frame::id_from_name`). btleplug collects the
// manufacturer data of a device, see `frame::Newest`, so its list of devices
// is cleared whenever one has two entries. The first scan asks for Bluetooth access: allow it for
// the terminal or the app that runs this program.
//
// iOS delivers advertisements only while the app is in front. `Live::rescan`
// starts the scan anew when it comes back.
#[cfg(target_vendor = "apple")]
pub async fn run(live: Arc<Live>, adapter: Option<String>, memory: Option<Memory>) {
    if adapter.is_some() {
        tracing::warn!("--adapter is ignored on Apple systems");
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
async fn scan(live: &Arc<Live>, memory: Option<&Memory>) -> anyhow::Result<()> {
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
                tracing::debug!("scanning again");
                continue;
            }
        };
        let (id, data) = match event {
            CentralEvent::StateUpdate(state) => {
                let on = state == CentralState::PoweredOn;
                live.scanning.store(on, Ordering::Relaxed);
                if !on {
                    tracing::warn!("Bluetooth is {state:?}");
                }
                continue;
            }
            CentralEvent::ManufacturerDataAdvertisement {
                id,
                manufacturer_data,
            } => (id, manufacturer_data),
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
            if crate::memory::remembers(&name) && live.records(&sensor) {
                live.note_clock_capable(&sensor);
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

/// Fills the holes in the history from the thermometers' memory, one
/// thermometer at a time. It does what it can: a failure is only logged, the
/// hole stays, and it tries again later.
#[cfg(target_vendor = "apple")]
async fn fill(
    live: Arc<Live>,
    memory: Memory,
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
            next = heard.recv() => match next {
                Some(next) => next,
                None => return,
            },
        };
        let manual = live
            .take_clock_request(&sensor)
            .filter(|reply| !reply.is_closed());
        if manual.is_none() && !plan.due(&sensor, crate::live::now()) {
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
        let read = tokio::select! {
            biased;
            _ = clock_updates.changed() => {
                plan = crate::memory::Plan::default();
                None
            },
            _ = away.wait_for(|a| *a) => None,
            read = fill_one(&live, &memory, &sensor, plan.day_first(&sensor), async |count| {
                ask(&p, count, set_clock).await
            }) => Some(read),
        };
        let idle = matches!(read, Some(Ok(None)));
        if let Some(read) = read {
            finish_read(&live, &mut plan, &sensor, read);
        }
        if !idle {
            // Also takes back a connection that was never made.
            let _ = tokio::time::timeout(Duration::from_secs(5), p.disconnect()).await;
        }
    }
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
#[cfg(any(target_os = "linux", target_vendor = "apple"))]
async fn fill_one(
    live: &Live,
    memory: &Memory,
    sensor: &str,
    day_first: bool,
    ask: impl AsyncFnOnce(i64) -> anyhow::Result<History>,
) -> HistoryResult {
    use crate::memory;

    let store = &memory.store;
    if memory.only_stored_sensors
        && !store
            .sensors()
            .await?
            .iter()
            .any(|entry| entry.id == sensor)
    {
        return Ok(None);
    }
    let now = crate::live::now() as i64;
    let oldest = now - memory::MOST * 60;
    let from = store.memory_read(sensor).await?.unwrap_or(0).max(oldest);
    let times = store.times(sensor, from).await?;
    let Some(gap) = memory::first_gap(&times, from, now, memory.interval) else {
        return Ok(None);
    };
    let (count, covered) = memory::count(gap, now, day_first);
    let mut progress = live.reading_history(sensor);
    let (records, asked) = ask(count).await?;
    let rows = memory::samples(sensor, &records, asked, memory.interval);
    // In parts, so that the app can read the store in between.
    let mut added = 0;
    for part in rows.chunks(1000) {
        let count = store.add_samples(part).await?;
        live.history_rows.fetch_add(count, Ordering::Relaxed);
        added += count;
    }
    if covered {
        store.set_memory_read(sensor, asked).await?;
    }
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

    let (notify, write) = connect_history(p).await?;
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
async fn connect_history(
    p: &btleplug::platform::Peripheral,
) -> anyhow::Result<(btleplug::api::Characteristic, btleplug::api::Characteristic)> {
    use crate::memory;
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
    Ok((find(memory::NOTIFY)?, find(memory::WRITE)?))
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
    let (_, write) = connect_history(p).await?;
    anyhow::ensure!(
        !reply.is_closed() && live.can_set_clock_once(sensor),
        "The manual clock update expired or the setting changed."
    );
    write_clock(p, &write).await
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
pub async fn run(_live: Arc<Live>, _adapter: Option<String>, _memory: Option<Memory>) {
    let _ = (Ordering::Relaxed, Duration::ZERO);
    tracing::warn!(
        "Bluetooth scanning needs Linux with BlueZ, macOS or iOS; serving stored data only"
    );
    std::future::pending::<()>().await;
}

#[cfg(all(test, any(target_os = "linux", target_vendor = "apple")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_separate_history_store_only_reads_registered_sensors() {
        let memory = Memory {
            store: Arc::new(Store::open("sqlite::memory:").await.unwrap()),
            interval: 60,
            only_stored_sensors: true,
        };
        let live = Live::default();
        let result = fill_one(&live, &memory, "A1B2", true, async |_| {
            panic!("a sensor absent from the shared database must not be connected")
        })
        .await
        .unwrap();
        assert!(result.is_none());
    }
}
