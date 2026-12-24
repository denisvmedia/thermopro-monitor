//! The history the thermometers keep themselves.
//!
//! The TP357S and the TP358S hold one record a minute, up to 20 days, and
//! give them over a Bluetooth connection. This module has the protocol and
//! decides what to read; it does no Bluetooth itself, `scanner` does.
//!
//! A read sends two fixed commands and a request for a number of records.
//! Some firmware requires a clock write before those commands. The answer
//! comes in pieces:
//!
//! | bytes  | meaning                                              |
//! |--------|------------------------------------------------------|
//! | 3      | `cc cc 01`                                           |
//! | 3      | length of the next two parts together (LE)           |
//! | 1      | `00`                                                 |
//! | 3 each | temperature in tenths, signed (LE), then humidity    |
//! | 1      | sum of everything after `cc cc`                      |
//! | 2      | `66 66`                                              |
//!
//! The newest record comes first, and the records carry no time: each is a
//! minute older than the one before. So an answer with a lost piece would put
//! readings at wrong times, and is thrown away.
//!
//! The protocol follows pytp357s and pasky/tp357; the answers of a real
//! TP358S have the same form. The TP357 and others use another one.

use std::collections::HashMap;

use crate::model::Sample;

/// Notifications with the answer.
pub const NOTIFY: &str = "00010203-0405-0607-0809-0a0b0c0d2b10";
/// Where the requests are written.
pub const WRITE: &str = "00010203-0405-0607-0809-0a0b0c0d2b11";

/// A thermometer ignores a request for more: 20 days of minutes.
pub const MOST: i64 = 28_800;
const DAY: i64 = 1_440;

/// Shorter holes come from lost advertisements. They do not show in a
/// chart and are not worth a connection.
const SMALLEST_GAP: i64 = 300;

pub(crate) const CHECK_AGAIN: i64 = 600;
pub(crate) const COMPLETE_COOLDOWN: i64 = 3600;
pub(crate) const PARTIAL_COOLDOWN: i64 = 20;

pub(crate) fn retry_delay(failures: u32) -> i64 {
    (15 * (1i64 << failures.min(8))).min(3600)
}

/// Whether the model with this advertised name gives its history this way.
pub fn remembers(name: &str) -> bool {
    crate::ingestion::Model::from_advertised_name(name).has_history()
}

/// A local date and time, as the thermometers take it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    pub year: u8,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// Monday is 1.
    pub weekday: u8,
}

impl Clock {
    /// The device's local time.
    #[cfg(unix)]
    pub fn local(ts: i64) -> Option<Clock> {
        let time = ts as libc::time_t;
        // SAFETY: both pointers are to values that live through the call.
        let tm = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&time, &mut tm).is_null() {
                return None;
            }
            tm
        };
        Some(Clock {
            year: (tm.tm_year % 100) as u8,
            month: tm.tm_mon as u8 + 1,
            day: tm.tm_mday as u8,
            hour: tm.tm_hour as u8,
            minute: tm.tm_min as u8,
            second: (tm.tm_sec as u8).min(59),
            weekday: (tm.tm_wday as u8 + 6) % 7 + 1,
        })
    }

    #[cfg(not(unix))]
    pub fn local(_ts: i64) -> Option<Clock> {
        None
    }

    fn date_time(&self) -> [u8; 6] {
        [
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
        ]
    }
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |a, b| a.wrapping_add(*b))
}

/// Sets the thermometer's clock.
pub fn set_clock(c: Clock) -> Vec<u8> {
    let mut out = vec![0xa5];
    out.extend(c.date_time());
    out.push(c.weekday);
    out.push(sum(&out));
    out
}

/// Asks for the newest `count` records, to be written in this order.
pub fn request(c: Clock, count: i64) -> [Vec<u8>; 3] {
    let count = count.clamp(1, MOST) as u16;
    let mut body = vec![0x01, 0x09, 0, 0, 0];
    body.extend(c.date_time());
    body.extend(count.to_le_bytes());
    let mut ask = vec![0xcc, 0xcc];
    ask.extend(&body);
    ask.extend([sum(&body), 0x66, 0x66]);
    [
        vec![0xcc, 0xcc, 0x02, 0x01, 0, 0, 0x01, 0x04, 0x66, 0x66],
        vec![0xcc, 0xcc, 0x04, 0, 0, 0, 0x04, 0x66, 0x66],
        ask,
    ]
}

/// Puts the pieces of an answer together.
#[derive(Default)]
pub struct Answer {
    bytes: Vec<u8>,
}

impl Answer {
    /// Takes one notification. True once the answer is whole.
    pub fn push(&mut self, piece: &[u8]) -> bool {
        if piece.starts_with(&[0xcc, 0xcc, 0x01]) && self.bytes.is_empty() {
            self.bytes = piece.to_vec();
        } else if !self.bytes.is_empty() {
            // The current reading comes in between, seven bytes from c2.
            let reading = piece.len() == 7 && piece[0] == 0xc2 && !piece.ends_with(&[0x66, 0x66]);
            if !reading {
                self.bytes.extend_from_slice(piece);
            }
        }
        self.whole().is_some_and(|n| self.bytes.len() >= n)
    }

    /// The length the answer says it has.
    fn whole(&self) -> Option<usize> {
        let n = self.bytes.get(3..6)?;
        Some(u32::from_le_bytes([n[0], n[1], n[2], 0]) as usize + 9)
    }

    /// The records, newest first: temperature and humidity, or `None` for a
    /// minute without a valid reading. `None` for a damaged answer.
    pub fn records(&self) -> Option<Vec<Option<(f64, f64)>>> {
        let b = &self.bytes;
        if b.len() < 10 || self.whole() != Some(b.len()) || !b.ends_with(&[0x66, 0x66]) {
            return None;
        }
        let records = &b[7..b.len() - 3];
        if !records.len().is_multiple_of(3) || sum(&b[2..b.len() - 3]) != b[b.len() - 3] {
            return None;
        }
        Some(
            records
                .as_chunks::<3>()
                .0
                .iter()
                .map(|r| {
                    let t = i16::from_le_bytes([r[0], r[1]]);
                    ((-500..=1000).contains(&t) && r[2] <= 100)
                        .then(|| (t as f64 / 10.0, r[2] as f64))
                })
                .collect(),
        )
    }
}

/// The records as rows for the store, `asked` being the time of the request.
/// The current interval is left to the live reading. With intervals longer
/// than a minute the newest record of each counts.
pub fn samples(
    sensor: &str,
    records: &[Option<(f64, f64)>],
    asked: i64,
    interval: i64,
) -> Vec<Sample> {
    let start = |ts: i64| ts - ts.rem_euclid(interval);
    let minute = asked - asked.rem_euclid(60);
    let mut last = start(asked);
    let mut out = Vec::new();
    for (i, record) in records.iter().enumerate() {
        let ts = start(minute - i as i64 * 60);
        let Some((temperature, humidity)) = *record else {
            continue;
        };
        if ts >= last {
            continue;
        }
        last = ts;
        out.push(Sample {
            sensor: sensor.into(),
            ts,
            temperature,
            humidity,
            co2: None,
            battery: None,
            rssi: None,
        });
    }
    out
}

/// Where the first hole between `from` and `to` begins. `stored` are the
/// times of the rows there, oldest first.
pub fn first_gap(stored: &[i64], from: i64, to: i64, interval: i64) -> Option<i64> {
    let least = SMALLEST_GAP.max(2 * interval);
    let mut seen = from;
    for &ts in stored.iter().chain([&to]) {
        if ts - seen > least {
            return Some(seen);
        }
        seen = seen.max(ts);
    }
    None
}

/// How many records to ask for to fill the hole from `gap`, and whether
/// that covers it. The last day comes first: it takes seconds, so every
/// thermometer has a chart before the slow reads begin.
pub fn count(gap: i64, now: i64, day_first: bool) -> (i64, bool) {
    let all = ((now - gap) / 60 + 2).clamp(1, MOST);
    if day_first && all > DAY {
        (DAY, false)
    } else {
        (all, true)
    }
}

/// When each thermometer is due. It is not asked again at once when it did
/// not answer, and not all the time when its link keeps losing readings.
#[derive(Default)]
pub struct Plan {
    next: HashMap<String, f64>,
    failed: HashMap<String, u32>,
    /// Has its last day already.
    day: HashMap<String, bool>,
}

impl Plan {
    pub fn due(&self, sensor: &str, now: f64) -> bool {
        self.next.get(sensor).is_none_or(|t| now >= *t)
    }

    /// A manual clock update may make a history read possible again.
    #[cfg(target_vendor = "apple")]
    pub fn retry(&mut self, sensor: &str) {
        self.next.remove(sensor);
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn after_manual_read(&mut self, sensor: &str, now: f64) {
        let next = self.next.entry(sensor.to_owned()).or_default();
        *next = next.max(now + PARTIAL_COOLDOWN as f64);
    }

    pub fn day_first(&self, sensor: &str) -> bool {
        !self.day.get(sensor).copied().unwrap_or(false)
    }

    /// There was no hole.
    pub fn nothing(&mut self, sensor: &str, now: f64) {
        self.next.insert(sensor.into(), now + CHECK_AGAIN as f64);
    }

    pub fn done(&mut self, sensor: &str, covered: bool, now: f64) {
        self.failed.remove(sensor);
        self.day.insert(sensor.into(), true);
        // The rest of the history after the others had their turn.
        let wait = if covered {
            COMPLETE_COOLDOWN
        } else {
            PARTIAL_COOLDOWN
        };
        self.next.insert(sensor.into(), now + wait as f64);
    }

    pub fn failed(&mut self, sensor: &str, now: f64) {
        let n = self.failed.entry(sensor.into()).or_default();
        *n += 1;
        // Soon at first: a phone has the app open for a minute or two.
        self.next
            .insert(sensor.into(), now + retry_delay(*n) as f64);
    }

    /// The app was away: look again now.
    pub fn awake(&mut self) {
        self.next.clear();
        self.failed.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_packets(fixture: &str) -> impl Iterator<Item = Vec<u8>> {
        fixture.lines().map(|packet| {
            (0..packet.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&packet[i..i + 2], 16).unwrap())
                .collect()
        })
    }

    #[test]
    fn tp358s_returns_history_without_a_clock_write() {
        let mut answer = Answer::default();
        let mut complete = false;
        for bytes in fixture_packets(include_str!("../tests/fixtures/tp358s-no-clock.hex")) {
            assert!(!complete);
            complete = answer.push(&bytes);
        }
        assert!(complete);
        let records = answer.records().unwrap();
        assert_eq!(records.len(), 120);
        assert!(records.iter().flatten().next().is_some());
    }

    #[test]
    fn tp358s_interrupted_history_yields_no_records() {
        let packets: Vec<_> =
            fixture_packets(include_str!("../tests/fixtures/tp358s-interrupted.hex")).collect();
        assert_eq!(packets.len(), 2);
        assert!(packets[0].starts_with(&[0xcc, 0xcc, 0x01]));
        let mut answer = Answer::default();
        for packet in packets {
            assert!(!answer.push(&packet));
            assert!(answer.records().is_none());
        }
    }

    const AT: Clock = Clock {
        year: 26,
        month: 12,
        day: 11,
        hour: 12,
        minute: 57,
        second: 39,
        weekday: 5,
    };

    fn answer(records: &[u8]) -> Vec<u8> {
        let mut b = vec![0xcc, 0xcc, 0x01];
        b.extend(&(records.len() as u32 + 1).to_le_bytes()[..3]);
        b.push(0);
        b.extend(records);
        b.push(sum(&b[2..]));
        b.extend([0x66, 0x66]);
        b
    }

    #[test]
    fn requests_as_a_real_tp358s_took_them() {
        assert_eq!(
            set_clock(AT),
            [0xa5, 0x1a, 0x0c, 0x0b, 0x0c, 0x39, 0x27, 0x05, 0x47]
        );
        assert_eq!(
            request(AT, 60)[2],
            [
                0xcc, 0xcc, 0x01, 0x09, 0, 0, 0, 0x1a, 0x0c, 0x0b, 0x0c, 0x39, 0x27, 0x3c, 0, 0xe3,
                0x66, 0x66
            ]
        );
        // Never more than the thermometer answers.
        assert_eq!(request(AT, 99_999)[2][13..15], [0x80, 0x70]);
    }

    #[cfg(unix)]
    #[test]
    fn the_local_clock() {
        let c = Clock::local(1_796_990_260).unwrap();
        assert_eq!((c.year, c.month), (26, 12));
        assert!((1..=7).contains(&c.weekday));
        // 2026-12-11 is a Friday; zones at the far ends may differ by a day.
        assert!((10..=12).contains(&c.day) && c.weekday == c.day - 6);
    }

    #[test]
    fn an_answer_in_pieces() {
        let whole = answer(&[
            0xdb, 0x00, 0x15, 0xcb, 0xff, 0x3c, 0xff, 0xff, 0xff, 0xdc, 0x00, 0x1a,
        ]);
        let mut a = Answer::default();
        assert!(!a.push(&[0xc2, 0, 0, 0xdb, 0, 0x1a, 0x2c]));
        assert!(!a.push(&[0xcc, 0xcc, 0x04, 0x08, 0, 0, 0x66, 0x66]));
        assert!(!a.push(&whole[..9]));
        // The current reading in between is not part of it.
        assert!(!a.push(&[0xc2, 0, 0, 0xdb, 0, 0x1a, 0x2c]));
        assert!(a.push(&whole[9..]));
        assert_eq!(
            a.records().unwrap(),
            [
                Some((21.9, 21.0)),
                Some((-5.3, 60.0)),
                None,
                Some((22.0, 26.0))
            ]
        );
    }

    #[test]
    fn a_damaged_answer_is_thrown_away() {
        let whole = answer(&[0xdb, 0x00, 0x15, 0xdb, 0x00, 0x15]);
        let read = |b: &[u8]| {
            let mut a = Answer::default();
            a.push(b);
            a.records()
        };
        assert!(read(&whole).is_some());
        assert!(read(&whole[..whole.len() - 2]).is_none());
        let mut lost = whole.clone();
        lost.drain(8..11);
        assert!(read(&lost).is_none());
        let mut wrong = whole.clone();
        wrong[8] = 1;
        assert!(read(&wrong).is_none());
        assert!(read(&[]).is_none());
        assert!(read(&[0xcc, 0xcc, 0x01]).is_none());
    }

    #[test]
    fn rows_a_minute_apart_without_the_current_one() {
        let r = [Some((1.0, 1.0)), Some((2.0, 2.0)), None, Some((4.0, 4.0))];
        let rows = samples("A1B2", &r, 6_030, 60);
        assert_eq!(
            rows.iter()
                .map(|s| (s.ts, s.temperature))
                .collect::<Vec<_>>(),
            [(5_940, 2.0), (5_820, 4.0)]
        );
        // Every five minutes: the newest of each.
        let r: Vec<_> = (0..12).map(|i| Some((i as f64, 50.0))).collect();
        let rows = samples("A1B2", &r, 6_030, 300);
        assert_eq!(
            rows.iter()
                .map(|s| (s.ts, s.temperature))
                .collect::<Vec<_>>(),
            [(5_700, 1.0), (5_400, 6.0), (5_100, 11.0)]
        );
    }

    #[test]
    fn finds_the_first_gap() {
        let rows = |a: i64, b: i64| (a..b).step_by(60).collect::<Vec<_>>();
        assert_eq!(first_gap(&rows(0, 6_000), 0, 6_000, 60), None);
        assert_eq!(first_gap(&[], 0, 6_000, 60), Some(0));
        // A lost advertisement or two is no gap.
        assert_eq!(first_gap(&[0, 60, 240, 300], 0, 360, 60), None);
        let mut two = rows(0, 3_000);
        two.extend(rows(4_200, 6_000));
        assert_eq!(first_gap(&two, 0, 6_000, 60), Some(2_940));
        assert_eq!(first_gap(&rows(0, 3_000), 0, 6_000, 60), Some(2_940));
        assert_eq!(first_gap(&[0, 900, 1_800], 0, 2_700, 900), None);
    }

    #[test]
    fn the_last_day_comes_first() {
        let now = 100 * 86_400;
        assert_eq!(count(now - 3_600, now, true), (62, true));
        assert_eq!(count(now - 10 * 86_400, now, true), (DAY, false));
        assert_eq!(count(now - 10 * 86_400, now, false), (14_402, true));
        assert_eq!(count(0, now, false), (MOST, true));
    }

    #[test]
    fn waking_rechecks_gaps_without_repeating_the_first_day_pass() {
        let mut plan = Plan::default();
        plan.done("A1B2", true, 1000.0);
        plan.failed("C3D4", 1000.0);
        assert!(!plan.due("A1B2", 1010.0));
        assert!(!plan.due("C3D4", 1010.0));

        plan.awake();

        assert!(plan.due("A1B2", 1010.0));
        assert!(!plan.day_first("A1B2"));
        assert!(plan.due("C3D4", 1010.0));
        assert!(plan.day_first("C3D4"));
    }

    #[test]
    fn waits_longer_after_each_failure() {
        let mut p = Plan::default();
        assert!(p.due("A1B2", 0.0) && p.day_first("A1B2"));
        p.failed("A1B2", 0.0);
        assert!(!p.due("A1B2", 29.0) && p.due("A1B2", 30.0));
        p.failed("A1B2", 30.0);
        assert!(!p.due("A1B2", 89.0) && p.due("A1B2", 90.0));
        p.done("A1B2", false, 400.0);
        assert!(p.due("A1B2", 420.0) && !p.day_first("A1B2"));
        p.done("A1B2", true, 500.0);
        assert!(!p.due("A1B2", 4_000.0));
        p.awake();
        assert!(p.due("A1B2", 4_000.0));
    }

    #[test]
    fn only_models_with_this_protocol() {
        assert!(remembers("TP358S (A1B2)") && remembers("TP357S (C3D4)"));
        assert!(!remembers("TP357 (E5F6)") && !remembers("TP359 (9C0D)"));
    }
}
