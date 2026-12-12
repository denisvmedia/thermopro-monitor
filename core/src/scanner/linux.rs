use std::sync::Arc;
use std::sync::atomic::Ordering;

use anyhow::{Context, bail};
use bluer::{Adapter, AdapterEvent, Device, DiscoveryFilter, DiscoveryTransport, Session, Uuid};
use futures::StreamExt;
use tokio::task::JoinSet;
use tokio::time::{Duration, sleep, timeout};

use super::{History, Memory, fill_one, finish_read};
use crate::{frame, live, memory};

pub async fn run(live: Arc<live::Live>, adapter: Option<String>, memory: Option<Memory>) {
    loop {
        if let Err(e) = scan(&live, adapter.as_deref(), memory.as_ref()).await {
            tracing::error!("scanner: {e:#}");
        }
        live.scanning.store(false, Ordering::Relaxed);
        // bluetoothd restarts, the adapter resets or powers off: try again.
        sleep(Duration::from_secs(15)).await;
    }
}

async fn scan(
    live: &Arc<live::Live>,
    adapter: Option<&str>,
    memory: Option<&Memory>,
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
    live.scanning.store(true, Ordering::Relaxed);
    tracing::info!("scanning on {}", adapter.name());

    let mut plan = memory::Plan::default();
    let mut reads = JoinSet::new();
    let mut reserved: Option<(String, Device)> = None;
    loop {
        let event = tokio::select! {
            event = events.next() => match event {
                Some(event) => event,
                None => break,
            },
            Some(result) = reads.join_next(), if !reads.is_empty() => {
                if let Some((sensor, device)) = reserved.take() {
                    finish_read(live, &mut plan, &sensor, result.unwrap_or_else(|e| Err(e.into())));
                    evict(&adapter, &device).await;
                }
                continue;
            }
        };
        let AdapterEvent::DeviceAdded(address) = event else {
            continue;
        };
        if reserved
            .as_ref()
            .is_some_and(|(_, device)| device.address() == address)
        {
            continue;
        }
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
        if let Some(reading) = frame::decode(&data) {
            let text = address.to_string();
            let now = live::now();
            live.hear(&text, reading, device.rssi().await.ok().flatten(), now);
            let sensor = frame::short_id(&text);
            if let Some(memory) = memory.filter(|_| {
                reserved.is_none()
                    && memory::remembers(&name)
                    && live.records(&sensor)
                    && plan.due(&sensor, now)
            }) {
                reserved = Some((sensor.clone(), device.clone()));
                let day_first = plan.day_first(&sensor);
                let live = live.clone();
                let memory = memory.clone();
                reads.spawn(async move {
                    fill_one(&live, &memory, &sensor, day_first, async |count| {
                        let set_clock = *live.thermometer_clock_updates.borrow();
                        read(&device, count, set_clock).await
                    })
                    .await
                });
                continue;
            }
        }
        evict(&adapter, &device).await;
    }

    // Let the bounded read disconnect before resetting discovery.
    live.scanning.store(false, Ordering::Relaxed);
    if let Some((sensor, device)) = reserved.take()
        && let Some(result) = reads.join_next().await
    {
        finish_read(
            live,
            &mut plan,
            &sensor,
            result.unwrap_or_else(|e| Err(e.into())),
        );
        evict(&adapter, &device).await;
    }
    bail!("discovery stopped")
}

async fn evict(adapter: &Adapter, device: &Device) {
    if !device.is_paired().await.unwrap_or(true)
        && !device.is_connected().await.unwrap_or(true)
        && let Err(e) = adapter.remove_device(device.address()).await
    {
        tracing::debug!("remove {}: {e}", device.address());
    }
}

async fn read(device: &Device, count: i64, set_clock: bool) -> anyhow::Result<History> {
    if timeout(Duration::from_secs(5), device.is_connected())
        .await
        .context("checking connection")??
    {
        bail!("already connected")
    }
    let result = async {
        timeout(Duration::from_secs(45), device.connect())
            .await
            .context("no connection")??;
        timeout(Duration::from_secs(150), transfer(device, count, set_clock))
            .await
            .context("history transfer timed out")?
    }
    .await;
    // Disconnect also cancels a Connect request still outstanding in BlueZ.
    let _ = timeout(Duration::from_secs(5), device.disconnect()).await;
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
