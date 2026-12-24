//! What several Bluetooth adapters of one computer share.
//!
//! Every adapter listens by itself. One of them at a time connects to a
//! device, and it should be the one that hears the device best, while the
//! others go on listening.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long an adapter counts as hearing a device.
const IN_RANGE: Duration = Duration::from_secs(60);
/// An adapter that heard nothing for this long cannot stand in for another.
const LISTENING: Duration = Duration::from_secs(20);
/// While one adapter delivers a sensor, the same from another is left out.
const SAME: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct Radios(Mutex<State>);

#[derive(Default)]
struct State {
    /// The radio that uses an adapter, by the adapter's name.
    adapters: HashMap<String, usize>,
    scanning: HashSet<usize>,
    last_heard: HashMap<usize, Instant>,
    /// The signal of each device at the radios that may connect.
    signals: HashMap<String, HashMap<usize, (i16, Instant)>>,
    /// The radios that could not connect to a device since the last success.
    failed: HashMap<String, HashSet<usize>>,
    delivered: HashMap<String, (usize, Instant)>,
}

impl Radios {
    /// Takes an adapter. False if another radio has it: it can be named both
    /// by its number and by its address.
    pub(super) fn take(&self, radio: usize, adapter: &str) -> bool {
        let mut state = self.0.lock().unwrap();
        state.adapters.retain(|_, owner| *owner != radio);
        *state.adapters.entry(adapter.to_owned()).or_insert(radio) == radio
    }

    /// Whether any radio scans, after this change.
    pub(super) fn scanning(&self, radio: usize, on: bool) -> bool {
        let mut state = self.0.lock().unwrap();
        if on {
            state.scanning.insert(radio);
        } else {
            state.scanning.remove(&radio);
        }
        !state.scanning.is_empty()
    }

    /// Takes note that this radio works.
    pub(super) fn heard(&self, radio: usize, now: Instant) {
        self.0.lock().unwrap().last_heard.insert(radio, now);
    }

    /// Takes note of a device in range of a radio that may connect to it.
    pub(super) fn signal(&self, radio: usize, device: &str, rssi: Option<i16>, now: Instant) {
        let mut state = self.0.lock().unwrap();
        let signals = state.signals.entry(device.to_owned()).or_default();
        signals.insert(radio, (rssi.unwrap_or(i16::MIN), now));
    }

    /// Whether to pass on a reading that this radio heard. False while
    /// another radio passes on the same sensor.
    pub(super) fn delivers(&self, radio: usize, sensor: &str, now: Instant) -> bool {
        let mut state = self.0.lock().unwrap();
        if let Some(&(owner, at)) = state.delivered.get(sensor)
            && owner != radio
            && now.duration_since(at) < SAME
        {
            return false;
        }
        state.delivered.insert(sensor.to_owned(), (radio, now));
        true
    }

    /// Whether some radio could connect to the device.
    pub(super) fn reachable(&self, device: &str, now: Instant) -> bool {
        let state = self.0.lock().unwrap();
        state.in_range(device, now).next().is_some()
    }

    /// Whether this radio is the one to connect to the device: it has the
    /// strongest signal of those that have not failed.
    pub(super) fn connects_best(&self, radio: usize, device: &str, now: Instant) -> bool {
        let mut state = self.0.lock().unwrap();
        let failed = state.failed.get(device);
        let untried = |r: &usize| failed.is_none_or(|f| !f.contains(r));
        let best = |only_untried: bool| {
            state
                .in_range(device, now)
                .filter(|(r, _)| !only_untried || untried(r))
                .max_by_key(|&(r, rssi)| (rssi, std::cmp::Reverse(r)))
                .map(|(r, _)| r)
        };
        let (first, any) = (best(true), best(false));
        if first.is_none() {
            // Every radio had its turn.
            state.failed.remove(device);
        }
        first.or(any) == Some(radio)
    }

    pub(super) fn connected(&self, radio: usize, device: &str, ok: bool) {
        let mut state = self.0.lock().unwrap();
        if ok {
            state.failed.remove(device);
        } else {
            let failed = state.failed.entry(device.to_owned()).or_default();
            failed.insert(radio);
        }
    }

    /// Whether another radio hears the thermometers while this one connects.
    pub(super) fn others_listen(&self, radio: usize, now: Instant) -> bool {
        let state = self.0.lock().unwrap();
        state.scanning.iter().any(|other| {
            *other != radio
                && state
                    .last_heard
                    .get(other)
                    .is_some_and(|at| now.duration_since(*at) < LISTENING)
        })
    }
}

impl State {
    fn in_range(&self, device: &str, now: Instant) -> impl Iterator<Item = (usize, i16)> {
        self.signals
            .get(device)
            .into_iter()
            .flatten()
            .filter(move |(_, (_, at))| now.duration_since(*at) < IN_RANGE)
            .map(|(radio, (rssi, _))| (*radio, *rssi))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strongest_radio_connects_and_the_next_one_after_a_failure() {
        let radios = Radios::default();
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let best = |now| {
            (0..2)
                .filter(|r| radios.connects_best(*r, "9012", now))
                .collect::<Vec<_>>()
        };
        assert!(best(start).is_empty() && !radios.reachable("9012", start));
        radios.signal(0, "9012", Some(-80), start);
        radios.signal(1, "9012", Some(-50), start);
        assert!(radios.reachable("9012", start));
        assert_eq!(best(start), [1]);
        radios.connected(1, "9012", false);
        assert_eq!(best(start), [0]);
        radios.connected(0, "9012", false);
        assert_eq!(best(start), [1]);
        radios.connected(1, "9012", true);
        assert_eq!(best(start), [1]);
        // Unplugged, or carried away.
        radios.signal(0, "9012", None, at(50));
        assert_eq!(best(at(61)), [0]);
        assert!(!radios.reachable("9012", at(120)));
    }

    #[test]
    fn a_single_radio_always_connects() {
        let radios = Radios::default();
        let now = Instant::now();
        radios.signal(0, "9012", None, now);
        for ok in [false, false, true] {
            assert!(radios.connects_best(0, "9012", now));
            radios.connected(0, "9012", ok);
        }
        assert!(!radios.others_listen(0, now));
    }

    #[test]
    fn one_radio_delivers_a_sensor_until_it_falls_silent() {
        let radios = Radios::default();
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        assert!(radios.delivers(0, "AB01", at(0)));
        assert!(!radios.delivers(1, "AB01", at(1)));
        assert!(radios.delivers(1, "AB02", at(1)));
        assert!(radios.delivers(0, "AB01", at(3)));
        assert!(!radios.delivers(1, "AB01", at(7)));
        assert!(radios.delivers(1, "AB01", at(8)));
        assert!(!radios.delivers(0, "AB01", at(9)));
    }

    #[test]
    fn a_radio_stands_in_only_while_it_hears_something() {
        let radios = Radios::default();
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        assert!(radios.scanning(0, true) && radios.scanning(1, true));
        assert!(!radios.others_listen(0, at(0)));
        radios.heard(1, at(0));
        assert!(radios.others_listen(0, at(19)) && !radios.others_listen(1, at(19)));
        assert!(!radios.others_listen(0, at(20)));
        assert!(radios.scanning(1, false));
        assert!(!radios.others_listen(0, at(1)));
        assert!(!radios.scanning(0, false));
    }

    #[test]
    fn an_adapter_belongs_to_one_radio() {
        let radios = Radios::default();
        assert!(radios.take(0, "hci0") && radios.take(0, "hci0"));
        assert!(!radios.take(1, "hci0"));
        // The numbers changed after the adapters were plugged in again.
        assert!(radios.take(0, "hci1") && radios.take(1, "hci0"));
    }
}
