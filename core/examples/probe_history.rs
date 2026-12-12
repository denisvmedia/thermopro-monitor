//! Run with cargo run -p thermopro-core --example probe_history -- help

#[cfg(not(target_os = "macos"))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("this probe uses CoreBluetooth on macOS");
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    apple::run()
}

#[cfg(target_os = "macos")]
mod apple {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use anyhow::{Context, bail, ensure};
    use btleplug::api::{
        Central, CentralEvent, CentralState, CharPropFlags, Characteristic, Manager as _,
        Peripheral as _, ScanFilter, WriteType,
    };
    use btleplug::platform::{Adapter, Manager, Peripheral};
    use futures::StreamExt;
    use thermopro_core::{frame, live, memory};
    use tokio::time::{Instant, sleep, timeout, timeout_at};

    const USAGE: &str = "probe_history list
probe_history inspect ID
probe_history read ID MINUTES [--set-clock]
probe_history legacy ID day|week|year

Inspect discovers GATT services without writes. Read tries the TP357S/TP358S
protocol. The optional --set-clock writes the local time to this thermometer.
Legacy tries the original TP357 protocol without writing the clock.
Only connect to a thermometer you own. Save raw traces locally.";

    #[derive(Clone, Copy)]
    enum Operation {
        Inspect,
        Read { minutes: i64, set_clock: bool },
        Legacy { opcode: u8, interval: i64 },
    }

    struct Seen {
        peripheral: Peripheral,
        model: String,
        rssi: Option<i16>,
        newest: frame::Newest,
        live_reading: Option<(i64, frame::Frame)>,
    }

    #[tokio::main]
    pub async fn run() -> anyhow::Result<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let request = match args.as_slice() {
            [] | ["help" | "--help" | "-h"] => {
                println!("{USAGE}");
                return Ok(());
            }
            ["list"] => None,
            ["inspect", id] => Some((*id, Operation::Inspect)),
            ["read", id, minutes] | ["read", id, minutes, "--set-clock"] => {
                let minutes = minutes.parse()?;
                ensure!(
                    (1..=memory::MOST).contains(&minutes),
                    "minutes must be between 1 and {}",
                    memory::MOST
                );
                Some((
                    *id,
                    Operation::Read {
                        minutes,
                        set_clock: args.len() == 4,
                    },
                ))
            }
            ["legacy", id, period] => {
                let (opcode, interval) = match *period {
                    "day" => (0xa7, 60),
                    "week" => (0xa6, 3600),
                    "year" => (0xa8, 3600),
                    _ => bail!("legacy period must be day, week, or year"),
                };
                Some((*id, Operation::Legacy { opcode, interval }))
            }
            _ => bail!("{USAGE}"),
        };

        let central = timeout(Duration::from_secs(8), Manager::new())
            .await
            .context("CoreBluetooth did not initialize")??
            .adapters()
            .await?
            .into_iter()
            .next()
            .context("no Bluetooth adapter")?;
        let mut events = central.events().await?;
        timeout(
            Duration::from_secs(8),
            central.start_scan(ScanFilter::default()),
        )
        .await
        .context("Bluetooth scan did not start")??;

        let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
        timeout(Duration::from_secs(15), async {
            while let Some(event) = events.next().await {
                let (id, manufacturer_data) = match event {
                    CentralEvent::ManufacturerDataAdvertisement {
                        id,
                        manufacturer_data,
                    } => (id, manufacturer_data),
                    CentralEvent::StateUpdate(state) => {
                        if state != CentralState::PoweredOn {
                            eprintln!("Bluetooth state: {state:?}");
                        }
                        continue;
                    }
                    _ => continue,
                };
                let Ok(peripheral) = central.peripheral(&id).await else {
                    continue;
                };
                let Ok(Some(props)) = peripheral.properties().await else {
                    continue;
                };
                let Some(name) = props.local_name else {
                    continue;
                };
                if !frame::is_thermometer(&name) {
                    continue;
                }
                let Some(short_id) = frame::id_from_name(&name) else {
                    continue;
                };
                let Some(model) = name.split_whitespace().next() else {
                    continue;
                };
                let device = seen.entry(short_id).or_insert_with(|| Seen {
                    peripheral,
                    model: model.to_owned(),
                    rssi: None,
                    newest: frame::Newest::default(),
                    live_reading: None,
                });
                ensure!(
                    device.peripheral.id() == id,
                    "more than one thermometer advertises the same ID"
                );
                device.rssi = props.rssi;
                if let Some(reading) = device
                    .newest
                    .of(&manufacturer_data)
                    .as_ref()
                    .and_then(frame::decode)
                {
                    device.live_reading = Some((live::now() as i64, reading));
                }
            }
            Ok::<_, anyhow::Error>(())
        })
        .await
        .unwrap_or(Ok(()))?;

        let result = if let Some((id, op)) = request {
            let device = seen
                .get(&id.to_ascii_uppercase())
                .context("that thermometer did not advertise during the scan")?;
            probe(&central, device, op).await
        } else {
            for (id, s) in &seen {
                println!("{} {id} RSSI {:?}", s.model, s.rssi);
            }
            if seen.is_empty() {
                eprintln!("No supported thermometer advertised during the scan.");
            }
            Ok(())
        };
        let _ = timeout(Duration::from_secs(5), central.stop_scan()).await;
        result
    }

    async fn probe(central: &Adapter, d: &Seen, op: Operation) -> anyhow::Result<()> {
        match op {
            Operation::Read { .. } => ensure!(
                ["TP357S", "TP358S"].contains(&d.model.as_str()),
                "the 0xcccc probe is limited to TP357S and TP358S"
            ),
            Operation::Legacy { .. } => {
                ensure!(d.model == "TP357", "the legacy probe is limited to TP357")
            }
            Operation::Inspect => {}
        }
        let p = &d.peripheral;
        let result = async {
            let start = Instant::now();
            timeout(Duration::from_secs(45), p.connect())
                .await
                .context("connection timed out")??;
            println!(
                "{} connected in {:.2}s, RSSI {:?}",
                d.model,
                start.elapsed().as_secs_f64(),
                d.rssi
            );
            timeout(Duration::from_secs(15), p.discover_services())
                .await
                .context("service discovery timed out")??;
            for service in p.services() {
                println!("service {}", service.uuid);
                for ch in service.characteristics {
                    println!("  {} {:?}", ch.uuid, ch.properties);
                }
            }
            if !matches!(op, Operation::Inspect) {
                transfer_with_events(central, d, op).await?;
            }
            Ok(())
        }
        .await;
        let _ = timeout(Duration::from_secs(5), p.disconnect()).await;
        result
    }

    async fn transfer_with_events(
        central: &Adapter,
        device: &Seen,
        op: Operation,
    ) -> anyhow::Result<()> {
        let p = &device.peripheral;
        let mut events = central.events().await?;
        let mut own_ads = 0;
        let mut other_ads = 0;
        let start = Instant::now();
        let target = p.id();
        let read = timeout(
            Duration::from_secs(150),
            transfer(p, op, device.live_reading),
        );
        tokio::pin!(read);
        let result = loop {
            tokio::select! {
                result = &mut read => break result.context("transfer time limit")?,
                event = events.next() => match event {
                    Some(CentralEvent::ManufacturerDataAdvertisement { id, .. }) if id == target => own_ads += 1,
                    Some(CentralEvent::ManufacturerDataAdvertisement { id, .. }) => {
                        if let Ok(other) = central.peripheral(&id).await
                            && let Ok(Some(props)) = other.properties().await
                            && props.local_name.as_deref().is_some_and(frame::is_thermometer)
                        {
                            other_ads += 1;
                        }
                    }
                    Some(CentralEvent::DeviceDisconnected(id)) if id == target => {
                        break Err(anyhow::anyhow!("thermometer disconnected during transfer"));
                    }
                    Some(_) => {}
                    None => break Err(anyhow::anyhow!("Bluetooth events ended")),
                }
            }
        };
        println!(
            "Transfer {:.2}s. Advertisements while connected: target {own_ads}, other thermometers {other_ads}",
            start.elapsed().as_secs_f64()
        );
        result
    }

    fn clock() -> anyhow::Result<memory::Clock> {
        memory::Clock::local(live::now() as i64).context("no local time")
    }

    async fn send(p: &Peripheral, c: &Characteristic, bytes: &[u8]) -> anyhow::Result<()> {
        let kind = if c.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE) {
            WriteType::WithoutResponse
        } else {
            WriteType::WithResponse
        };
        timeout(Duration::from_secs(5), p.write(c, bytes, kind))
            .await
            .context("write timed out")??;
        Ok(())
    }

    async fn transfer(
        p: &Peripheral,
        op: Operation,
        live_reading: Option<(i64, frame::Frame)>,
    ) -> anyhow::Result<()> {
        let chars = p.characteristics();
        let find = |uuid: &str| {
            chars
                .iter()
                .find(|c| c.uuid.to_string() == uuid)
                .with_context(|| format!("no history characteristic {uuid}"))
        };
        let notify = find(memory::NOTIFY)?;
        let write = find(memory::WRITE)?;
        let mut pieces = p.notifications().await?;
        timeout(Duration::from_secs(8), p.subscribe(notify))
            .await
            .context("subscribe timed out")??;

        let asked;
        match op {
            Operation::Read { minutes, set_clock } => {
                if set_clock {
                    send(p, write, &memory::set_clock(clock()?)).await?;
                    sleep(Duration::from_secs(1)).await;
                }
                asked = live::now() as i64;
                for line in memory::request(clock()?, minutes) {
                    send(p, write, &line).await?;
                    sleep(Duration::from_millis(200)).await;
                }
            }
            Operation::Legacy { opcode, .. } => {
                asked = live::now() as i64;
                send(p, write, &[opcode, 1, 0, opcode.rotate_left(4)]).await?;
            }
            Operation::Inspect => unreachable!("checked before subscribing"),
        }
        println!("Request epoch {asked}");

        let mut answer = memory::Answer::default();
        let mut legacy_count = 0;
        let mut started = false;
        let idle = Duration::from_secs(10);
        let mut deadline = Instant::now() + idle;
        loop {
            let piece = timeout_at(deadline, pieces.next())
                .await
                .context("no history notification for ten seconds")?
                .context("notifications ended")?;
            if piece.uuid != notify.uuid {
                continue;
            }
            print!("raw ");
            for byte in &piece.value {
                print!("{byte:02x}");
            }
            println!();
            match op {
                Operation::Read { .. } => {
                    started |= piece.value.starts_with(&[0xcc, 0xcc, 1]);
                    if started && !(piece.value.len() == 7 && piece.value[0] == 0xc2) {
                        deadline = Instant::now() + idle;
                    }
                    if !answer.push(&piece.value) {
                        continue;
                    }
                    let records = answer.records().context("damaged history response")?;
                    println!("{} minute records, newest first", records.len());
                    let minute = asked - asked.rem_euclid(60);
                    if let Some((live_ts, live)) = live_reading
                        && let Ok(i) = usize::try_from(minute / 60 - live_ts / 60)
                        && let Some(Some((temperature, humidity))) = records.get(i)
                    {
                        println!(
                            "Live comparison at the estimated minute: {:.1} C and {} RH percentage points apart (advertisement {}s before request)",
                            (temperature - live.temperature).abs(),
                            (humidity - live.humidity).abs(),
                            asked - live_ts
                        );
                    }
                    println!("estimated_epoch,temperature_c,humidity");
                    for (i, record) in records.iter().enumerate() {
                        let time = minute - 60 * i as i64;
                        if let Some((temperature, humidity)) = record {
                            println!("{time},{temperature:.1},{humidity}");
                        } else {
                            println!("{time},,");
                        }
                    }
                    break;
                }
                Operation::Legacy { opcode, interval } => {
                    if piece.value.first() == Some(&0xc2) && legacy_count > 0 {
                        println!("{legacy_count} legacy records, reported step {interval}s");
                        break;
                    }
                    if piece.value.first() == Some(&opcode) {
                        deadline = Instant::now() + idle;
                        let data = piece
                            .value
                            .get(4..19)
                            .context("short legacy history packet")?;
                        let packet_index = u16::from_le_bytes([piece.value[1], piece.value[2]]);
                        let (rows, _) = data.as_chunks::<3>();
                        for (i, row) in rows.iter().enumerate() {
                            if row[..2] == [0xff, 0xff] {
                                println!("record {packet_index}:{i} missing");
                            } else {
                                let temperature =
                                    f64::from(i16::from_le_bytes([row[0], row[1]])) / 10.0;
                                println!(
                                    "record {packet_index}:{i} {temperature:.1} C {}%",
                                    row[2]
                                );
                            }
                            legacy_count += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
