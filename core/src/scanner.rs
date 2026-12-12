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
//! thermometers are never paired or connected. On Apple systems the app
//! connects to read what they remember, see `memory`.

#[cfg(target_vendor = "apple")]
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::live::Live;
use crate::store::Store;

/// Where to put what the thermometers remember, see `memory`.
#[derive(Clone)]
pub struct Memory {
    pub store: Arc<Store>,
    /// Seconds between stored samples.
    pub interval: i64,
}

#[cfg(target_os = "linux")]
pub async fn run(live: Arc<Live>, adapter: Option<String>, memory: Option<Memory>) {
    // Reading the thermometers' memory is not built for BlueZ yet.
    let _ = memory;
    loop {
        if let Err(e) = scan(&live, adapter.as_deref()).await {
            tracing::error!("scanner: {e:#}");
        }
        live.scanning.store(false, Ordering::Relaxed);
        // bluetoothd restarts, the adapter resets or powers off: try again.
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

#[cfg(target_os = "linux")]
async fn scan(live: &Live, adapter: Option<&str>) -> anyhow::Result<()> {
    use bluer::{AdapterEvent, DiscoveryFilter, DiscoveryTransport};
    use futures::StreamExt;

    let session = bluer::Session::new().await?;
    let adapter = match adapter {
        Some(name) => session.adapter(name)?,
        None => session.default_adapter().await?,
    };
    if !adapter.is_powered().await? {
        anyhow::bail!("adapter {} is powered off", adapter.name());
    }
    adapter
        .set_discovery_filter(DiscoveryFilter {
            transport: DiscoveryTransport::Le,
            duplicate_data: true,
            ..Default::default()
        })
        .await?;
    let mut events = adapter.discover_devices().await?;
    live.scanning.store(true, Ordering::Relaxed);
    tracing::info!("scanning on {}", adapter.name());
    while let Some(event) = events.next().await {
        let AdapterEvent::DeviceAdded(address) = event else {
            continue;
        };
        let device = adapter.device(address)?;
        let name = device.name().await.ok().flatten().unwrap_or_default();
        let text = address.to_string();
        // Every thermometer is decoded, so new ones can be found even with
        // --known-only; Live decides what to record.
        if !crate::frame::is_thermometer(&name) {
            continue;
        }
        let data = device
            .manufacturer_data()
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        let rssi = device.rssi().await.ok().flatten();
        if let Some(f) = crate::frame::decode(&data) {
            live.hear(&text, f, rssi, crate::live::now());
        }
        if !device.is_paired().await.unwrap_or(true)
            && let Err(e) = adapter.remove_device(address).await
        {
            tracing::debug!("remove {text}: {e}");
        }
    }
    anyhow::bail!("discovery stopped")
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
        if !plan.due(&sensor, crate::live::now()) {
            continue;
        }
        let _connection = connection.lock().await;
        let Ok(p) = central.peripheral(&id).await else {
            continue;
        };
        let read = tokio::select! {
            biased;
            _ = clock_updates.changed() => {
                plan = crate::memory::Plan::default();
                None
            },
            _ = away.wait_for(|a| *a) => None,
            read = fill_one(&memory, &plan, &p, &sensor, set_clock) => Some(read),
        };
        let now = crate::live::now();
        let idle = matches!(read, Some(Ok(None)));
        match read {
            Some(Ok(None)) => plan.nothing(&sensor, now),
            Some(Ok(Some((rows, covered)))) => {
                tracing::info!("{sensor}: {rows} minutes from its memory");
                plan.done(&sensor, covered, now);
            }
            Some(Err(e)) => {
                tracing::info!("{sensor}: its memory was not read: {e:#}");
                plan.failed(&sensor, now);
            }
            None => {}
        }
        if !idle {
            // Also takes back a connection that was never made.
            let _ = tokio::time::timeout(Duration::from_secs(5), p.disconnect()).await;
        }
    }
}

/// Reads what is missing of one thermometer. Returns how many rows came and
/// whether that was all, or `None` when nothing is missing.
#[cfg(target_vendor = "apple")]
async fn fill_one(
    memory: &Memory,
    plan: &crate::memory::Plan,
    p: &btleplug::platform::Peripheral,
    sensor: &str,
    set_clock: bool,
) -> anyhow::Result<Option<(usize, bool)>> {
    use crate::memory;

    let store = &memory.store;
    let now = crate::live::now() as i64;
    let oldest = now - memory::MOST * 60;
    let from = store.memory_read(sensor).await?.unwrap_or(0).max(oldest);
    let times = store.times(sensor, from).await?;
    let Some(gap) = memory::first_gap(&times, from, now, memory.interval) else {
        return Ok(None);
    };
    let (count, covered) = memory::count(gap, now, plan.day_first(sensor));
    let (records, asked) = ask(p, count, set_clock).await?;
    let rows = memory::samples(sensor, &records, asked, memory.interval);
    // In parts, so that the app can read the store in between.
    for part in rows.chunks(1000) {
        store.add_samples(part).await?;
    }
    if covered {
        store.set_memory_read(sensor, asked).await?;
    }
    Ok(Some((rows.len(), covered)))
}

/// Connects, asks for the newest `count` records, and returns them with the
/// time of the request.
#[cfg(target_vendor = "apple")]
async fn ask(
    p: &btleplug::platform::Peripheral,
    count: i64,
    set_clock: bool,
) -> anyhow::Result<(Vec<Option<(f64, f64)>>, i64)> {
    use anyhow::Context;
    use btleplug::api::{Peripheral, WriteType};
    use futures::StreamExt;
    use tokio::time::{sleep, timeout};

    use crate::memory::{self, Answer, Clock};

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
            .with_context(|| format!("no characteristic {uuid}"))
    };
    let (notify, write) = (find(memory::NOTIFY)?, find(memory::WRITE)?);
    let mut notifications = p.notifications().await?;
    timeout(Duration::from_secs(10), p.subscribe(notify))
        .await
        .context("no notifications")??;

    let clock = || Clock::local(crate::live::now() as i64).context("no local time");
    if set_clock {
        p.write(
            write,
            &memory::set_clock(clock()?),
            WriteType::WithoutResponse,
        )
        .await?;
        sleep(Duration::from_secs(1)).await;
    }
    let asked = crate::live::now() as i64;
    for line in memory::request(clock()?, count) {
        p.write(write, &line, WriteType::WithoutResponse).await?;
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

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
pub async fn run(_live: Arc<Live>, _adapter: Option<String>, _memory: Option<Memory>) {
    let _ = (Ordering::Relaxed, Duration::ZERO);
    tracing::warn!(
        "Bluetooth scanning needs Linux with BlueZ, macOS or iOS; serving stored data only"
    );
    std::future::pending::<()>().await;
}
