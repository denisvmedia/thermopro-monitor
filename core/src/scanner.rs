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
//! thermometers are never paired or connected.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::live::Live;

#[cfg(target_os = "linux")]
pub async fn run(live: Arc<Live>, adapter: Option<String>) {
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
// ID in its advertised name (see `frame::id_from_name`). CoreBluetooth
// delivers every advertisement with its own manufacturer data, so there is
// no cache to clear. The first scan asks for Bluetooth access: allow it for
// the terminal or the app that runs this program.
//
// iOS delivers advertisements only while the app is in front. `Live::rescan`
// starts the scan anew when it comes back.
#[cfg(target_vendor = "apple")]
pub async fn run(live: Arc<Live>, adapter: Option<String>) {
    if adapter.is_some() {
        tracing::warn!("--adapter is ignored on Apple systems");
    }
    loop {
        if let Err(e) = scan(&live).await {
            tracing::error!("scanner: {e:#}");
        }
        live.scanning.store(false, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

#[cfg(target_vendor = "apple")]
async fn scan(live: &Live) -> anyhow::Result<()> {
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
        let id = match event {
            CentralEvent::StateUpdate(state) => {
                let on = state == CentralState::PoweredOn;
                live.scanning.store(on, Ordering::Relaxed);
                if !on {
                    tracing::warn!("Bluetooth is {state:?}");
                }
                continue;
            }
            CentralEvent::DeviceDiscovered(id)
            | CentralEvent::DeviceUpdated(id)
            | CentralEvent::ManufacturerDataAdvertisement { id, .. } => id,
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
        if let Some(f) = crate::frame::decode(&props.manufacturer_data) {
            live.hear(&sensor, f, props.rssi, crate::live::now());
        }
    }
    anyhow::bail!("Bluetooth events stopped")
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
pub async fn run(_live: Arc<Live>, _adapter: Option<String>) {
    let _ = (Ordering::Relaxed, Duration::ZERO);
    tracing::warn!(
        "Bluetooth scanning needs Linux with BlueZ, macOS or iOS; serving stored data only"
    );
    std::future::pending::<()>().await;
}
