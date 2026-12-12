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

    const USAGE: &str = "probe_history list [SECONDS]
probe_history observe ID SECONDS
probe_history inspect ID [HOLD_SECONDS]
probe_history read ID MINUTES [--set-clock | --interrupt-after PACKETS]
probe_history legacy ID day|week|year

An extended list reports advertisement counts. Observe prints live CSV
readings for one thermometer without connecting.
Inspect discovers GATT services without writes. Hold the connection for up to
120 seconds to count advertisements. Read tries the TP357S/TP358S protocol.
The optional --set-clock writes the local time to this thermometer.
Use --interrupt-after to disconnect during a partial history response.
Legacy tries the original TP357 protocol without writing the clock.
Only connect to a thermometer you own. Save raw traces locally.";

    enum Command<'a> {
        List(Option<u64>),
        Observe { id: String, seconds: u64 },
        Probe { id: &'a str, operation: Operation },
    }

    #[derive(Clone, Copy)]
    enum Operation {
        Inspect {
            hold_seconds: u64,
        },
        Read {
            minutes: i64,
            set_clock: bool,
            interrupt_after: Option<usize>,
        },
        Legacy {
            opcode: u8,
            interval: i64,
        },
    }

    struct Seen {
        peripheral: Peripheral,
        model: String,
        rssi: Option<i16>,
        advertisements: u64,
        newest: frame::Newest,
        live_reading: Option<(i64, frame::Frame)>,
    }

    #[tokio::main]
    pub async fn run() -> anyhow::Result<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let command = match args.as_slice() {
            [] | ["help" | "--help" | "-h"] => {
                println!("{USAGE}");
                return Ok(());
            }
            ["list"] => Command::List(None),
            ["list", seconds] => Command::List(Some(seconds.parse()?)),
            ["observe", id, seconds] => Command::Observe {
                id: id.to_ascii_uppercase(),
                seconds: seconds.parse()?,
            },
            ["inspect", id] => Command::Probe {
                id,
                operation: Operation::Inspect { hold_seconds: 0 },
            },
            ["inspect", id, seconds] => {
                let hold_seconds = seconds.parse()?;
                ensure!(
                    (1..=120).contains(&hold_seconds),
                    "hold must be between 1 and 120 seconds"
                );
                Command::Probe {
                    id,
                    operation: Operation::Inspect { hold_seconds },
                }
            }
            ["read", id, minutes, options @ ..] => {
                let minutes = minutes.parse()?;
                ensure!(
                    (1..=memory::MOST).contains(&minutes),
                    "minutes must be between 1 and {}",
                    memory::MOST
                );
                let (set_clock, interrupt_after) = match options {
                    [] => (false, None),
                    ["--set-clock"] => (true, None),
                    ["--interrupt-after", count] => {
                        let count = count.parse()?;
                        ensure!(count > 0, "packet count must be positive");
                        (false, Some(count))
                    }
                    _ => bail!("{USAGE}"),
                };
                Command::Probe {
                    id,
                    operation: Operation::Read {
                        minutes,
                        set_clock,
                        interrupt_after,
                    },
                }
            }
            ["legacy", id, period] => {
                let (opcode, interval) = match *period {
                    "day" => (0xa7, 60),
                    "week" => (0xa6, 3600),
                    "year" => (0xa8, 3600),
                    _ => bail!("legacy period must be day, week, or year"),
                };
                Command::Probe {
                    id,
                    operation: Operation::Legacy { opcode, interval },
                }
            }
            _ => bail!("{USAGE}"),
        };
        let scan_seconds = match &command {
            Command::List(Some(seconds)) | Command::Observe { seconds, .. } => *seconds,
            _ => 15,
        };
        ensure!(scan_seconds > 0, "scan duration must be positive");
        let observing = if let Command::Observe { id, .. } = &command {
            println!("epoch,temperature_c,humidity");
            Some(id.as_str())
        } else {
            None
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
        let scan_end = Instant::now()
            .checked_add(Duration::from_secs(scan_seconds))
            .context("scan duration is out of range")?;
        timeout_at(scan_end, async {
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
                let observed = observing == Some(short_id.as_str());
                let device = seen.entry(short_id).or_insert_with(|| Seen {
                    peripheral,
                    model: model.to_owned(),
                    rssi: None,
                    advertisements: 0,
                    newest: frame::Newest::default(),
                    live_reading: None,
                });
                ensure!(
                    device.peripheral.id() == id,
                    "more than one thermometer advertises the same ID"
                );
                if let Some(rssi) = props.rssi.filter(|&signal| signal != 127) {
                    device.rssi = Some(rssi);
                }
                device.advertisements += 1;
                if let Some(reading) = device
                    .newest
                    .of(&manufacturer_data)
                    .as_ref()
                    .and_then(frame::decode)
                {
                    let epoch = live::now() as i64;
                    if observed {
                        println!("{epoch},{:.1},{}", reading.temperature, reading.humidity);
                    }
                    device.live_reading = Some((epoch, reading));
                }
            }
            Ok::<_, anyhow::Error>(())
        })
        .await
        .unwrap_or(Ok(()))?;

        let result = match command {
            Command::Probe { id, operation } => match seen.get(&id.to_ascii_uppercase()) {
                Some(device) => probe(&central, device, operation).await,
                None => Err(anyhow::anyhow!(
                    "that thermometer did not advertise during the scan"
                )),
            },
            Command::Observe { id, .. } => seen
                .get(&id)
                .and_then(|device| device.live_reading.as_ref())
                .map(|_| ())
                .context("no decoded live reading from that thermometer during the scan"),
            Command::List(seconds) => {
                for (id, s) in &seen {
                    print!("{} {id} RSSI {:?}", s.model, s.rssi);
                    if seconds.is_some() {
                        print!(" advertisements {}", s.advertisements);
                    }
                    println!();
                }
                if seen.is_empty() {
                    eprintln!("No supported thermometer advertised during the scan.");
                }
                Ok(())
            }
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
            Operation::Inspect { .. } => {}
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
            if !matches!(op, Operation::Inspect { hold_seconds: 0 }) {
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
        let run = async {
            match op {
                Operation::Inspect { hold_seconds } => {
                    sleep(Duration::from_secs(hold_seconds)).await;
                    Ok(())
                }
                _ => transfer(p, op, device.live_reading).await,
            }
        };
        let read = timeout(Duration::from_secs(150), run);
        tokio::pin!(read);
        let result = loop {
            tokio::select! {
                result = &mut read => break result.context("transfer time limit").and_then(std::convert::identity),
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
        let activity = if matches!(op, Operation::Inspect { .. }) {
            "Connection hold"
        } else {
            "Transfer"
        };
        println!(
            "{activity} {:.2}s. Advertisements while connected: target {own_ads}, other thermometers {other_ads}",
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
            Operation::Read {
                minutes, set_clock, ..
            } => {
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
            Operation::Inspect { .. } => unreachable!("checked before subscribing"),
        }
        println!("Request epoch {asked}");

        let mut answer = memory::Answer::default();
        let mut legacy_count = 0;
        let mut history_packets = 0;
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
                Operation::Read {
                    interrupt_after, ..
                } => {
                    started |= piece.value.starts_with(&[0xcc, 0xcc, 1]);
                    let current_reading = piece.value.len() == 7
                        && piece.value[0] == 0xc2
                        && !piece.value.ends_with(&[0x66, 0x66]);
                    let history = started && !current_reading;
                    if history {
                        history_packets += 1;
                        deadline = Instant::now() + idle;
                    }
                    if !answer.push(&piece.value) {
                        if history && interrupt_after == Some(history_packets) {
                            println!("Disconnecting after {history_packets} history packets");
                            timeout(Duration::from_secs(5), p.disconnect())
                                .await
                                .context("disconnect timed out")??;
                            bail!("history read deliberately interrupted");
                        }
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
