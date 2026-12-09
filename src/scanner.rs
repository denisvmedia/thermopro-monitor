//! Listens to the thermometers through BlueZ (Linux only).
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

#[cfg(not(target_os = "linux"))]
pub async fn run(_live: Arc<Live>, _adapter: Option<String>) {
    let _ = (Ordering::Relaxed, Duration::ZERO);
    tracing::warn!("Bluetooth scanning needs Linux with BlueZ; serving stored data only");
    std::future::pending::<()>().await;
}
