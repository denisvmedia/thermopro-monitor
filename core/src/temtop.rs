//! The Bluetooth protocol of Temtop air monitors, as far as a reading needs.
//!
//! Unlike the thermometers, a Temtop does not advertise its readings: it
//! must be connected to and asked. It takes one connection at a time and
//! cannot be seen meanwhile, so a connection is kept as short as possible,
//! and only monitors named in the options are connected to.
//!
//! ```text
//! request  5A A5 <length>  <command> <serial, 10 bytes> <body>    <checksum>
//! answer   D5 C8 <length>  <command> <serial, 10 bytes> <payload> <checksum>
//! ```
//!
//! The checksum is the sum of the bytes after the header, modulo 256. The
//! numbers are big endian. Checked with a C1+; the protocol is described in
//! <https://github.com/denisvmedia/temtop-cli/blob/main/docs/protocol.md>.

use std::collections::{BTreeSet, HashMap};
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use crate::model::Reading;

pub const NOTIFY: &str = "00010203-0405-0607-0809-0a0b0c0d2b10";
pub const WRITE: &str = "00010203-0405-0607-0809-0a0b0c0d2b11";
/// What a monitor calls itself in a connection. BlueZ then shows this in place
/// of the advertised name, which has the serial number.
pub const CONNECTED_NAME: &str = "Temtop AQM";

/// Asks for the current reading. Safe to repeat.
const READ: u8 = 0x80;
/// Asks how many records the monitor has stored. Safe to repeat.
const STORED: u8 = 0x87;
/// Asks for the next one or two of them. Each is given only once.
const NEXT: u8 = 0x88;
/// The bytes of one record.
const RECORD: usize = 18;
/// The most records taken in one connection. A monitor stores one every half
/// hour, so this is a day; the rest follows at the next connections.
const MOST_RECORDS: usize = 48;
/// No more records are asked for in a connection that has lasted this long.
pub const LONGEST_VISIT: Duration = Duration::from_secs(12);
/// How long to wait for an answer before asking again. The first request
/// after the subscription is often lost.
pub const ANSWER_TIME: Duration = Duration::from_millis(1500);
pub const TRIES: usize = 4;

/// The allowed seconds between two questions. More often would keep the
/// monitor busy for its own app; less often, the page would call it silent.
pub const EVERY: RangeInclusive<u64> = 60..=480;

/// After one failure, sooner than the usual interval, but not at once: the
/// phone app may be using the monitor. If it fails again, the monitor is
/// probably too far away, and the thermometers are not heard during an
/// attempt: then it waits longer, up to four intervals.
const RETRY: Duration = Duration::from_secs(60);

/// A monitor's advertised identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    serial: [u8; 10],
}

impl Monitor {
    /// Reads an advertised name: `C1+_` and a serial number of 20 digits.
    /// The other models use the same frames, but nobody has checked them.
    pub fn from_name(name: &str) -> Option<Self> {
        let digits = name.trim().strip_prefix("C1+_")?;
        if digits.len() != 20 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut serial = [0; 10];
        for (byte, pair) in serial.iter_mut().zip(digits.as_bytes().chunks(2)) {
            *byte = (pair[0] - b'0') * 10 + (pair[1] - b'0');
        }
        Some(Self { serial })
    }

    /// The last four digits of the serial number. They have the form of a
    /// thermometer's ID, so the plan and the history treat both alike.
    pub fn id(&self) -> String {
        format!("{:02}{:02}", self.serial[8], self.serial[9])
    }

    fn request(&self, command: u8) -> Vec<u8> {
        let mut frame = vec![0x5a, 0xa5, 12, command];
        frame.extend(self.serial);
        frame.push(1);
        frame.push(checksum(&frame[2..]));
        frame
    }

    /// What an answer to a request carries. `None` for any other notification:
    /// the monitor also sends some by itself.
    fn payload<'a>(&self, command: u8, frame: &'a [u8]) -> Option<&'a [u8]> {
        let (sum, rest) = frame.split_last()?;
        (rest.len() >= 14
            && rest[..2] == [0xd5, 0xc8]
            && rest[3] == command
            && rest[4..14] == self.serial
            && checksum(&rest[2..]) == *sum)
            .then(|| &rest[14..])
    }

    /// Reads the twelve bytes that a reading and a record have in common.
    fn values(&self, b: &[u8], seen: f64) -> Option<Reading> {
        let word = |at: usize| u16::from_be_bytes([b[at], b[at + 1]]);
        let temperature = f64::from(word(2) as i16) / 10.0;
        let humidity = f64::from(word(4)) / 10.0;
        if !(-40.0..=100.0).contains(&temperature) || humidity > 100.0 {
            return None;
        }
        let id = self.id();
        Some(Reading {
            name: id.clone(),
            sensor: id,
            temperature,
            humidity,
            // Zero while the sensor warms up.
            co2: Some(word(8)).filter(|ppm| *ppm > 0),
            battery: None,
            rssi: None,
            seen,
        })
    }
}

/// The questions of one connection, in their order: the current reading, then
/// the stored records. What was answered stays here if the connection ends
/// early, because the monitor does not give a record again.
#[derive(Debug)]
pub struct Visit {
    monitor: Monitor,
    rssi: Option<i16>,
    /// What to ask next.
    ask: Option<u8>,
    history: bool,
    /// Unix time minus the monitor's clock, which may be hours off.
    offset: f64,
    /// The records still to come in this connection.
    left: usize,
    pub reading: Option<Reading>,
    pub records: Vec<Reading>,
}

impl Visit {
    pub fn new(monitor: Monitor, history: bool) -> Self {
        Self {
            monitor,
            rssi: None,
            ask: Some(READ),
            history,
            offset: 0.0,
            left: 0,
            reading: None,
            records: Vec::new(),
        }
    }

    pub fn note_rssi(&mut self, rssi: Option<i16>) {
        self.rssi = rssi;
    }

    /// The next request, and how often it may be sent. `None` at the end.
    pub fn question(&self) -> Option<(Vec<u8>, usize)> {
        let command = self.ask?;
        // Asking for records again would skip those of a lost answer.
        let tries = if command == NEXT { 1 } else { TRIES };
        Some((self.monitor.request(command), tries))
    }

    /// Takes a notification. Returns whether it answers the question.
    pub fn answer(&mut self, frame: &[u8], now: f64) -> bool {
        let Some(command) = self.ask else {
            return false;
        };
        let Some(b) = self.monitor.payload(command, frame) else {
            return false;
        };
        match command {
            READ => {
                if b.len() < 22 {
                    return false;
                }
                let Some(mut reading) = self.monitor.values(&b[8..20], now) else {
                    return false;
                };
                // Four bars. Like the thermometers', the lowest level is 1.
                reading.battery = Some((b[20].min(4) * 25).max(1));
                reading.rssi = self.rssi;
                self.reading = Some(reading);
                let clock = clock(&b[1..7]);
                // The clock tells no seconds, so only whole minutes count: a
                // clock that is right gives zero.
                self.offset = clock.map_or(0.0, |at| ((now - at) / 60.0).floor() * 60.0);
                self.ask = (self.history && clock.is_some()).then_some(STORED);
            }
            STORED => {
                if b.len() < 5 {
                    return false;
                }
                let word = |at: usize| usize::from(u16::from_be_bytes([b[at], b[at + 1]]));
                let known = b[0] != 0 && word(3) == RECORD;
                self.left = if known { word(1).min(MOST_RECORDS) } else { 0 };
                self.ask = (self.left > 0).then_some(NEXT);
            }
            _ => {
                let (records, _) = b.get(3..).unwrap_or_default().as_chunks::<RECORD>();
                self.left = match records.len() {
                    0 => 0,
                    n => self.left.saturating_sub(n),
                };
                for r in records {
                    // A clock that was set since then can give a later time.
                    if let Some(at) = clock(&r[..6]).map(|at| at + self.offset)
                        && at <= now
                        && let Some(reading) = self.monitor.values(&r[6..], at)
                    {
                        self.records.push(reading);
                    }
                }
                self.ask = (self.left > 0).then_some(NEXT);
            }
        }
        true
    }
}

/// The seconds of a date and time as if it were UTC: year in two bytes,
/// month, day, hour, minute.
fn clock(b: &[u8]) -> Option<f64> {
    let year = i64::from(u16::from_be_bytes([b[0], b[1]]));
    let [month, day, hour, minute] = [b[2], b[3], b[4], b[5]].map(i64::from);
    if !(2020..2100).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
    {
        return None;
    }
    // Days since 1970, with years that begin in March.
    let (y, m) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + day - 1 - 719_468;
    Some((days * 86_400 + hour * 3600 + minute * 60) as f64)
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, b| sum.wrapping_add(*b))
}

/// Which monitors to ask, and how often.
#[derive(Debug, Clone, Default)]
pub struct Options {
    wanted: BTreeSet<String>,
    every: Duration,
}

impl Options {
    /// `serials` are serial numbers, or their last four digits or more.
    pub fn new(serials: &[String], every: Duration) -> Result<Self> {
        let mut wanted = BTreeSet::new();
        for serial in serials {
            let digits = serial.trim();
            ensure!(
                (4..=20).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()),
                "a Temtop is chosen by the last four digits of its serial number, or more, not {serial:?}"
            );
            wanted.insert(digits[digits.len() - 4..].to_owned());
        }
        ensure!(
            wanted.is_empty() || EVERY.contains(&every.as_secs()),
            "a Temtop can be asked every {} to {} seconds",
            EVERY.start(),
            EVERY.end()
        );
        Ok(Self { wanted, every })
    }

    pub fn any(&self) -> bool {
        !self.wanted.is_empty()
    }

    pub fn wants(&self, id: &str) -> bool {
        self.wanted.contains(id)
    }
}

/// Remembers when each monitor was asked, and with what result.
#[derive(Debug, Default)]
pub struct Schedule {
    /// With the number of failures since the last answer.
    asked: HashMap<String, (Instant, u32)>,
}

impl Schedule {
    pub fn due(&self, options: &Options, id: &str, now: Instant) -> bool {
        options.wants(id)
            && self.asked.get(id).is_none_or(|&(at, failures)| {
                let wait = match failures {
                    0 => options.every,
                    1 => RETRY.min(options.every),
                    2 => options.every,
                    3 => options.every * 2,
                    _ => options.every * 4,
                };
                now.duration_since(at) >= wait
            })
    }

    /// When a monitor was asked last, to let the longest waiting one go first.
    pub fn asked(&self, id: &str) -> Option<Instant> {
        self.asked.get(id).map(|&(at, _)| at)
    }

    pub fn finished(&mut self, id: &str, ok: bool, now: Instant) {
        let before = self.asked.get(id).map_or(0, |&(_, failures)| failures);
        let failures = if ok { 0 } else { before.saturating_add(1) };
        self.asked.insert(id.to_owned(), (now, failures));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor() -> Monitor {
        Monitor::from_name("C1+_10203040506070809012").unwrap()
    }

    /// An answer as a C1+ gave it: 807 ppm, 24.5 °C, 38.5 %, four bars.
    fn answer(command: u8, change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut payload = vec![0, 0x07, 0xea, 12, 24, 11, 2, 0];
        for value in [0u16, 245, 385, 0, 807, 0] {
            payload.extend(value.to_be_bytes());
        }
        payload.extend([4, 1]);
        framed(command, 33, &payload, change)
    }

    fn framed(command: u8, n: u8, b: &[u8], change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut frame = vec![0xd5, 0xc8, n, command];
        frame.extend(monitor().serial);
        frame.extend(b);
        change(&mut frame);
        frame.push(checksum(&frame[2..]));
        frame
    }

    fn read(frame: &[u8]) -> Option<Reading> {
        let mut visit = Visit::new(monitor(), false);
        visit.note_rssi(Some(-53));
        assert_eq!(visit.answer(frame, 100.0), visit.question().is_none());
        visit.reading
    }

    #[test]
    fn names() {
        assert_eq!(monitor().id(), "9012");
        assert_eq!(monitor().serial, [10, 20, 30, 40, 50, 60, 70, 80, 90, 12]);
        assert_eq!(
            Monitor::from_name("C1+_10203040506070800007").unwrap().id(),
            "0007"
        );
        for name in [
            "C1+",
            "C1+_1020",
            "TP358S (A1B2)",
            "C1+_1020304050607080901x",
        ] {
            assert_eq!(Monitor::from_name(name), None);
        }
        assert_eq!(
            crate::config::normalize_id(&monitor().id()).as_deref(),
            Some("9012")
        );
    }

    #[test]
    fn request_frame() {
        assert_eq!(
            Visit::new(monitor(), true).question(),
            Some((
                vec![
                    0x5a, 0xa5, 12, 0x80, 10, 20, 30, 40, 50, 60, 70, 80, 90, 12, 1, 0x5b
                ],
                TRIES
            ))
        );
    }

    #[test]
    fn a_reading() {
        let r = read(&answer(READ, |_| {})).unwrap();
        assert_eq!(r.sensor, "9012");
        assert_eq!((r.temperature, r.humidity), (24.5, 38.5));
        assert_eq!((r.co2, r.battery), (Some(807), Some(100)));
        assert_eq!((r.rssi, r.seen), (Some(-53), 100.0));

        let cold = answer(READ, |f| {
            f[24..26].copy_from_slice(&(-53i16).to_be_bytes());
            f[30..32].copy_from_slice(&[0, 0]);
            f[34] = 0;
        });
        let r = read(&cold).unwrap();
        assert_eq!((r.temperature, r.co2, r.battery), (-5.3, None, Some(1)));
    }

    #[test]
    fn unusable_answers() {
        assert!(read(&[]).is_none());
        // What it sends by itself, another monitor's, a cut and a damaged one.
        assert!(read(&answer(0xe1, |_| {})).is_none());
        assert!(read(&answer(READ, |f| f[13] = 13)).is_none());
        assert!(read(&answer(READ, |f| f.truncate(30))).is_none());
        let mut damaged = answer(READ, |_| {});
        damaged[31] ^= 1;
        assert!(read(&damaged).is_none());
        let hot = answer(READ, |f| f[24..26].copy_from_slice(&2000u16.to_be_bytes()));
        assert!(read(&hot).is_none());
    }

    #[test]
    fn clocks() {
        assert_eq!(clock(&[0x07, 0xea, 12, 24, 11, 2]), Some(1_798_110_120.0));
        assert_eq!(clock(&[0x07, 0xe8, 2, 29, 0, 0]), Some(1_709_164_800.0));
        assert_eq!(clock(&[0, 0, 0, 0, 0, 0]), None);
    }

    #[test]
    fn takes_the_stored_records_and_corrects_their_time() {
        // The monitor's clock is eight hours behind.
        let now = 1_798_110_120.0 + 8.0 * 3600.0 + 30.0;
        let record = |hour: u8, minute: u8, ppm: u16| {
            let mut b = vec![0x07, 0xea, 12, 24, hour, minute];
            for value in [0u16, 238, 369, 0, ppm, 0] {
                b.extend(value.to_be_bytes());
            }
            b
        };
        let next = |records: &[Vec<u8>]| {
            let b = [vec![0x20, 0, 18], records.concat()].concat();
            framed(NEXT, records.len() as u8, &b, |_| {})
        };
        let mut visit = Visit::new(monitor(), true);
        assert!(visit.answer(&answer(READ, |_| {}), now));
        assert_eq!(visit.question(), Some((monitor().request(STORED), TRIES)));
        // Not what was asked.
        assert!(!visit.answer(&answer(READ, |_| {}), now));
        assert!(visit.answer(&framed(STORED, 18, &[1, 0, 3, 0, 18, 11, 22], |_| {}), now));
        assert_eq!(visit.question(), Some((monitor().request(NEXT), 1)));
        assert!(visit.answer(&next(&[record(10, 0, 792), record(10, 30, 801)]), now));
        assert!(visit.question().is_some());
        // From before the clock was set back.
        assert!(visit.answer(&next(&[record(19, 0, 640)]), now));
        assert!(visit.question().is_none());
        let taken: Vec<_> = visit
            .records
            .iter()
            .map(|r| (now - 30.0 - r.seen, r.co2))
            .collect();
        assert_eq!(taken, [(3720.0, Some(792)), (1920.0, Some(801))]);
        assert_eq!(
            (visit.records[0].temperature, visit.records[0].battery),
            (23.8, None)
        );

        let mut empty = Visit::new(monitor(), true);
        assert!(empty.answer(&answer(READ, |_| {}), now));
        assert!(empty.answer(&framed(STORED, 18, &[0, 0, 0, 0, 18, 11, 22], |_| {}), now));
        assert!(empty.question().is_none());
    }

    #[test]
    fn only_the_chosen_ones_and_not_too_often() {
        let five = Duration::from_secs(300);
        let options = |s: &str, every| Options::new(&[s.to_string()], every);
        assert!(options("901", five).is_err());
        assert!(options("A012", five).is_err());
        assert!(options("9012", Duration::from_secs(5)).is_err());
        assert!(Options::new(&[], Duration::ZERO).is_ok());

        for chosen in ["9012", " 10203040506070809012 "] {
            let (o, mut s) = (options(chosen, five).unwrap(), Schedule::default());
            let now = Instant::now();
            assert!(s.due(&o, "9012", now) && !s.due(&o, "9013", now));
            s.finished("9012", true, now);
            assert!(!s.due(&o, "9012", now + Duration::from_secs(299)));
            assert!(s.due(&o, "9012", now + five));
            s.finished("9012", false, now);
            assert!(!s.due(&o, "9012", now + Duration::from_secs(59)));
            assert!(s.due(&o, "9012", now + RETRY));
            // One that cannot be reached is asked less and less often.
            for wait in [five, five * 2, five * 4, five * 4] {
                s.finished("9012", false, now);
                assert!(!s.due(&o, "9012", now + wait - RETRY));
                assert!(s.due(&o, "9012", now + wait));
            }
            s.finished("9012", true, now);
            assert!(s.due(&o, "9012", now + five));
        }
        assert!(!Schedule::default().due(&Options::default(), "9012", Instant::now()));
    }
}
