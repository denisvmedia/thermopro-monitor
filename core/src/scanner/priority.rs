use std::collections::HashMap;
use std::time::{Duration, Instant};

const LIVE_WINDOW: Duration = Duration::from_secs(30);
const READY_TO_PAUSE: Duration = Duration::from_secs(16);
const SCAN_STALL: Duration = Duration::from_secs(45);
const BETWEEN_READS: Duration = Duration::from_secs(45);
const AFTER_DROPOUT: Duration = Duration::from_secs(300);
const RECENTLY_ACTIVE: Duration = Duration::from_secs(60);
const READY_TO_RESET: Duration = Duration::from_secs(12);
// Reserve the rest of the live minute for controller recovery, discovery,
// and the first advertisement from each recently active thermometer.
const MAX_AGE_AT_DISCONNECT: Duration = Duration::from_secs(27);

pub(super) struct LiveFirst {
    scanning_since: Instant,
    first_reading: Option<Instant>,
    history_after: Instant,
    last_seen: HashMap<String, Instant>,
}

impl LiveFirst {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            scanning_since: now,
            first_reading: None,
            history_after: now,
            last_seen: HashMap::new(),
        }
    }

    pub(super) fn started(&mut self, now: Instant) {
        self.scanning_since = now;
        self.first_reading = None;
    }

    pub(super) fn heard(&mut self, sensor: &str, now: Instant) {
        self.first_reading.get_or_insert(now);
        self.last_seen
            .retain(|_, seen| now.duration_since(*seen) < RECENTLY_ACTIVE);
        self.last_seen.insert(sensor.to_owned(), now);
    }

    pub(super) fn can_read(&self, now: Instant) -> bool {
        now >= self.history_after
            && self
                .first_reading
                .is_some_and(|first| now.duration_since(first) >= LIVE_WINDOW)
            && self.last_seen.values().all(|seen| {
                let age = now.duration_since(*seen);
                age <= READY_TO_PAUSE || age >= LIVE_WINDOW
            })
    }

    /// Whether an air monitor may be connected to. Without any thermometer in
    /// range there is nobody to wait for.
    pub(super) fn can_ask(&self, now: Instant) -> bool {
        self.can_read(now)
            || (self.last_seen.is_empty()
                && now >= self.history_after
                && now.duration_since(self.scanning_since) >= READY_TO_RESET)
    }

    pub(super) fn protected_read_deadline(&self, now: Instant, prepared: bool) -> Option<Instant> {
        let oldest = self
            .last_seen
            .values()
            .copied()
            .filter(|seen| now.duration_since(*seen) < RECENTLY_ACTIVE)
            .min()?;
        (now >= self.history_after
            && (!prepared || oldest >= self.scanning_since)
            && now.duration_since(oldest) <= READY_TO_RESET)
            .then(|| oldest + MAX_AGE_AT_DISCONNECT)
    }

    pub(super) fn stalled(&self, now: Instant) -> bool {
        !self.last_seen.is_empty()
            && now.duration_since(self.scanning_since) >= SCAN_STALL
            && self
                .last_seen
                .values()
                .all(|seen| now.duration_since(*seen) >= SCAN_STALL)
    }

    pub(super) fn yielded(&mut self, now: Instant) {
        self.history_after = now + AFTER_DROPOUT;
    }

    pub(super) fn finished(&mut self, now: Instant) {
        self.history_after = self.history_after.max(now + BETWEEN_READS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yields_to_a_silent_peer_and_holds_off_after_restarting_discovery() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut health = LiveFirst::new(start);
        health.started(start);
        health.heard("AB01", at(5));
        health.heard("AB02", at(10));
        health.heard("AB01", at(34));
        assert!(!health.can_read(at(34)));
        assert!(!health.can_read(at(35)));
        health.heard("AB02", at(36));
        assert!(health.can_read(at(36)));
        health.yielded(at(40));
        health.finished(at(41));
        assert!(health.stalled(at(81)));
        health.started(at(82));
        health.heard("AB01", at(83));
        assert!(!health.stalled(at(84)));
        assert!(!health.can_read(at(339)));
        assert!(health.can_read(at(340)));
    }

    #[test]
    fn asks_an_air_monitor_between_live_readings_or_when_it_is_alone() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut health = LiveFirst::new(start);
        assert!(!health.can_ask(at(5)));
        assert!(health.can_ask(at(12)));
        health.finished(at(12));
        assert!(!health.can_ask(at(56)));
        assert!(health.can_ask(at(57)));
        health.heard("AB01", at(58));
        assert!(!health.can_ask(at(59)));
        health.heard("AB01", at(88));
        assert!(health.can_ask(at(88)));
    }

    #[test]
    fn completion_reserves_time_for_live_readings_before_another_connection() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut health = LiveFirst::new(start);
        health.heard("AB01", start);
        health.finished(at(40));
        assert!(!health.can_read(at(84)));
        assert!(health.can_read(at(85)));
    }

    #[test]
    fn restart_history_accounts_for_every_recently_active_peer() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut health = LiveFirst::new(start);
        health.heard("AB01", start);
        health.heard("AB02", at(19));
        assert_eq!(health.protected_read_deadline(at(20), false), None);

        health.heard("AB01", at(21));
        assert_eq!(health.protected_read_deadline(at(30), false), Some(at(46)));
        assert_eq!(health.protected_read_deadline(at(31), false), Some(at(46)));
        assert_eq!(health.protected_read_deadline(at(32), false), None);

        health.heard("AB01", at(51));
        assert_eq!(health.protected_read_deadline(at(51), false), None);
        health.heard("AB01", at(79));
        assert_eq!(health.protected_read_deadline(at(79), false), Some(at(106)));
    }

    #[test]
    fn prepared_read_waits_for_new_advertisements_instead_of_another_full_warmup() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut health = LiveFirst::new(start);
        health.heard("AB01", at(5));
        health.heard("AB02", at(7));

        health.started(at(10));
        health.heard("AB01", at(12));
        assert_eq!(health.protected_read_deadline(at(12), true), None);

        health.heard("AB02", at(16));
        assert!(!health.can_read(at(16)));
        assert_eq!(health.protected_read_deadline(at(16), true), Some(at(39)));
    }
}
