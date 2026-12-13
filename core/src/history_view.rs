use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{memory, model::Bucket};

const VIEW_SECONDS: i64 = 45;
const MAX_VIEWS: usize = 128;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Gap {
    pub from: i64,
    pub to: i64,
}

impl Gap {
    fn covers_slots(self, other: Self, interval: i64) -> bool {
        // Compare bucket starts. A rolling chart often shifts by a few
        // seconds while still showing the same missing samples.
        let boundary = |ts: i64| (ts - 1).div_euclid(interval);
        boundary(self.from) <= boundary(other.from) && boundary(other.to) <= boundary(self.to)
    }

    pub(crate) fn minutes(self, now: i64) -> i64 {
        memory::count(self.from, now, false).0
    }

    pub(crate) fn contains(self, ts: i64) -> bool {
        self.from <= ts && ts < self.to
    }
}

/// Prefer the newest empty run that is actually visible at this chart's
/// resolution. Existing buckets occupy their whole interval. The collector
/// can only fetch a suffix of the device's memory, so a newer gap costs less
/// radio time. Give the newest live buckets time to arrive.
pub(crate) fn visible_gap(
    from: i64,
    to: i64,
    step: i64,
    interval: i64,
    points: &[Bucket],
    now: i64,
) -> Option<Gap> {
    let from = from.max(now - memory::MOST * 60 + 60);
    let to = to.min(now - 2 * interval);
    let minimum = step.max(interval);
    if to.saturating_sub(from) < minimum {
        return None;
    }
    let mut end = to;
    for bucket in points.iter().rev() {
        let bucket_end = bucket.ts.saturating_add(step);
        if bucket.ts >= end {
            continue;
        }
        if end - bucket_end.max(from) >= minimum {
            return Some(Gap {
                from: bucket_end.max(from),
                to: end,
            });
        }
        end = end.min(bucket.ts);
        if end <= from {
            return None;
        }
    }
    (end - from >= minimum).then_some(Gap { from, to: end })
}

#[derive(Default)]
pub(crate) struct Views(Mutex<HashMap<Uuid, View>>);

struct View {
    revision: u64,
    expires: i64,
    demand: Option<(String, Gap)>,
}

#[derive(Default)]
pub(crate) struct Demand(HashMap<String, Vec<Gap>>);

impl Views {
    pub(crate) fn update(&self, id: Uuid, revision: u64, demand: Option<(&str, Gap)>, now: i64) {
        let mut views = self.0.lock().unwrap();
        views.retain(|_, v| v.expires > now);
        if views.get(&id).is_some_and(|v| v.revision >= revision)
            || (!views.contains_key(&id) && views.len() >= MAX_VIEWS)
        {
            return;
        }
        views.insert(
            id,
            View {
                revision,
                expires: now + VIEW_SECONDS,
                demand: demand.map(|(sensor, gap)| (sensor.to_owned(), gap)),
            },
        );
    }

    pub(crate) fn demand(&self, now: i64) -> Demand {
        let mut views = self.0.lock().unwrap();
        views.retain(|_, v| v.expires > now);
        let mut demand = Demand::default();
        for (sensor, gap) in views.values().filter_map(|v| v.demand.as_ref()) {
            demand.0.entry(sensor.clone()).or_default().push(*gap);
        }
        demand
    }
}

impl Demand {
    pub(crate) fn newest(&self, sensor: &str) -> Option<Gap> {
        self.0
            .get(sensor)?
            .iter()
            .copied()
            .max_by_key(|g| (g.from, g.to))
    }

    pub(crate) fn still_visible(&self, sensor: &str, gap: Gap, interval: i64) -> bool {
        self.0
            .get(sensor)
            .is_some_and(|gaps| gaps.iter().any(|g| g.covers_slots(gap, interval)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bucket(ts: i64) -> Bucket {
        Bucket {
            ts,
            temperature: 21.0,
            temperature_min: 21.0,
            temperature_max: 21.0,
            humidity: 45.0,
        }
    }

    #[test]
    fn considers_only_the_rendered_span_at_its_resolution() {
        let points = [bucket(600), bucket(900), bucket(1500), bucket(2100)];
        assert_eq!(
            visible_gap(900, 1800, 300, 60, &points, 2500),
            Some(Gap {
                from: 1200,
                to: 1500
            })
        );
        assert_eq!(visible_gap(900, 1200, 300, 60, &points, 2500), None);
        assert_eq!(visible_gap(2100, 2200, 300, 60, &points, 2200), None);
    }

    #[test]
    fn outdated_loads_cannot_reopen_a_closed_view_and_tabs_expire() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let views = Views::default();
        let gap = Gap { from: 10, to: 20 };
        views.update(a, 2, Some(("AB01", gap)), 100);
        views.update(b, 1, Some(("AB02", gap)), 100);
        views.update(a, 3, None, 101);
        views.update(a, 2, Some(("AB01", gap)), 102);
        let demand = views.demand(102);
        assert_eq!(demand.newest("AB01"), None);
        assert_eq!(demand.newest("AB02"), Some(gap));
        assert_eq!(views.demand(145).newest("AB02"), None);
    }

    #[test]
    fn shifts_that_leave_the_same_missing_minutes_keep_the_assignment_visible() {
        let leased = Gap { from: 58, to: 119 };
        assert!(Gap { from: 60, to: 120 }.covers_slots(leased, 60));
        assert!(!Gap { from: 61, to: 121 }.covers_slots(leased, 60));
    }
}
