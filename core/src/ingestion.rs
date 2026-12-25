//! Server-owned persistence and recovery planning. The radio only executes a
//! bounded read and reports the slots it actually got.

use std::{collections::HashMap, sync::Arc, sync::RwLock, sync::atomic::Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::{
    history_view::{Demand, Gap, Views},
    live::{HistoryStatus, Live},
    memory,
    model::{Reading, Sample},
    store::{
        Store,
        ingestion::{Observation, Receipt, Write},
    },
};

pub const BODY_LIMIT: usize = 1024 * 1024;
pub const RETRY_AGE: i64 = 48 * 3600;
const FUTURE_SKEW: i64 = 120;
/// A monitor that was out of range for long can have old records.
const RECORD_AGE: i64 = 366 * 86_400;
const RECEIPT_AGE: i64 = RETRY_AGE + 3600;
const LEASE_SECONDS: i64 = 90;
const BLE_SECONDS: i64 = 30;
const MANUAL_RETRY_SECONDS: i64 = 45;
const MAX_SENSORS: usize = 256;
pub const AVAILABILITY: f64 = 120.0;
pub const POLL_SECONDS: u64 = 15;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    Tp357s,
    Tp358s,
    Unsupported,
}

impl Model {
    pub fn from_advertised_name(name: &str) -> Self {
        if name.starts_with("TP357S") {
            Self::Tp357s
        } else if name.starts_with("TP358S") {
            Self::Tp358s
        } else {
            Self::Unsupported
        }
    }

    pub fn has_history(self) -> bool {
        self != Self::Unsupported
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Available {
    pub sensor: String,
    pub model: Model,
    pub history: bool,
    pub seen: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Poll {
    pub scanning: bool,
    pub devices: Vec<Available>,
    pub progress: Option<Progress>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Progress {
    pub attempt_id: Uuid,
    pub phase: Phase,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Reading,
    QueuedForDelivery,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Assignment {
    pub job_id: Uuid,
    pub attempt_id: Uuid,
    pub sensor: String,
    pub model: Model,
    pub minutes: i64,
    pub expires_at: i64,
    #[serde(default)]
    pub accepts_deferred: bool,
}

impl Assignment {
    pub fn can_start(&self, now: i64) -> bool {
        self.expires_at - now >= BLE_SECONDS
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Jobs {
    pub assignment: Option<Assignment>,
    pub check_after_seconds: u64,
    /// Whether the server takes [`Payload::Records`].
    #[serde(default)]
    pub accepts_records: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Batch {
    pub id: Uuid,
    #[serde(flatten)]
    pub payload: Payload,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    Live {
        readings: Vec<Reading>,
    },
    History {
        job_id: Uuid,
        sensor: String,
        #[serde(flatten)]
        report: Report,
    },
    /// What an air monitor stored by itself, with corrected times.
    Records {
        readings: Vec<Reading>,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Report {
    Decoded {
        asked_at: i64,
        slots: Vec<Option<(f64, f64)>>,
    },
    Failed,
    Unsupported,
    Deferred,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Ack {
    pub added_history_rows: u64,
}

#[derive(Debug)]
pub enum Reject {
    Invalid(&'static str),
    Conflict(&'static str),
    Storage(anyhow::Error),
}

impl From<anyhow::Error> for Reject {
    fn from(error: anyhow::Error) -> Self {
        Self::Storage(error)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Lease {
    assignment: Assignment,
    owner: String,
    issued_at: i64,
    requested_gap: i64,
    #[serde(default)]
    visible_until: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    additional_gaps: Vec<Gap>,
    phase: Option<Phase>,
}

impl Lease {
    fn gaps(&self) -> impl Iterator<Item = Gap> + Clone + '_ {
        self.visible_until
            .map(|to| Gap {
                from: self.requested_gap,
                to,
            })
            .into_iter()
            .chain(self.additional_gaps.iter().copied())
    }
}

#[derive(Debug, Deserialize, Serialize)]
enum Outcome {
    Complete,
    Partial,
    Short,
    Empty,
    Unsupported,
    Failed,
    Expired,
}

impl Outcome {
    fn label(&self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Short => "short",
            Self::Empty => "empty",
            Self::Unsupported => "unsupported",
            Self::Failed => "failed",
            Self::Expired => "expired",
        }
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum RecoveryPhase {
    NoGaps,
    Disabled,
    Unsupported,
    Reading,
    Saving,
    Offline,
    Waiting,
    Backoff,
}

#[derive(Serialize)]
pub struct HistoryRecovery {
    phase: RecoveryPhase,
    gaps: usize,
    manual: bool,
    can_sync: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_result: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_at: Option<i64>,
}

#[derive(Default, Deserialize, Serialize)]
struct Recovery {
    next: i64,
    failures: u32,
    lease: Option<Lease>,
    #[serde(default)]
    expired_attempt: Option<Lease>,
    #[serde(default)]
    retry_job: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_manual_retry: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    deferred: bool,
    outcome: Option<Outcome>,
}

impl Recovery {
    fn manual_retry_available(&self, now: i64) -> bool {
        self.lease.is_none() && !self.recent_manual_retry(now)
    }

    fn recent_manual_retry(&self, now: i64) -> bool {
        self.last_manual_retry
            .is_some_and(|at| now - at < MANUAL_RETRY_SECONDS)
    }
}

pub struct Ingestion {
    store: Arc<Store>,
    live: Arc<Live>,
    interval: i64,
    views: Views,
    collector_history: RwLock<HashMap<String, bool>>,
    #[cfg(target_os = "macos")]
    local_sync: std::sync::atomic::AtomicBool,
    #[cfg(target_os = "macos")]
    local_retries: std::sync::Mutex<HashMap<String, LocalRetry>>,
    /// Records of air monitors that the store could not take yet.
    unsaved: std::sync::Mutex<Vec<Reading>>,
    // Both the native app and the server open one owner per main store.
    // Order planning, delivery and forget across concurrent calls.
    order: Mutex<()>,
}

#[cfg(target_os = "macos")]
struct LocalRetry {
    view: Uuid,
    expires: i64,
    gaps: Vec<Gap>,
}

impl Ingestion {
    pub(crate) fn new(store: Arc<Store>, live: Arc<Live>, interval: i64) -> Arc<Self> {
        Arc::new(Self {
            store,
            live,
            interval,
            views: Views::default(),
            collector_history: RwLock::default(),
            #[cfg(target_os = "macos")]
            local_sync: false.into(),
            #[cfg(target_os = "macos")]
            local_retries: std::sync::Mutex::default(),
            unsaved: std::sync::Mutex::default(),
            order: Mutex::new(()),
        })
    }

    async fn recovery_state(&self, sensor: &str) -> anyhow::Result<Recovery> {
        self.store
            .recovery_state(sensor)
            .await?
            .map(|state| serde_json::from_str(&state))
            .transpose()
            .map(|state| state.unwrap_or_default())
            .map_err(Into::into)
    }

    fn collector_history(&self, sensor: &str) -> Option<bool> {
        #[cfg(target_os = "macos")]
        if self.local_sync.load(Ordering::Relaxed) {
            return Some(true);
        }
        self.collector_history.read().unwrap().get(sensor).copied()
    }

    pub(crate) async fn history_recovery(
        &self,
        sensor: &str,
        gaps: usize,
        now: i64,
    ) -> anyhow::Result<HistoryRecovery> {
        let state = self.recovery_state(sensor).await?;
        let supported = self.live.history_supported(sensor);
        let enabled = self.collector_history(sensor);
        let active = state
            .lease
            .as_ref()
            .filter(|lease| lease.assignment.expires_at > now);
        let manual = gaps > 0
            && enabled == Some(true)
            && supported == Some(true)
            && self.live.records(sensor);
        let retry_at = (state.failures > 0 && state.next > now).then_some(state.next);
        let phase = if gaps == 0 {
            RecoveryPhase::NoGaps
        } else if supported == Some(false) {
            RecoveryPhase::Unsupported
        } else if enabled == Some(false) || !self.live.records(sensor) {
            RecoveryPhase::Disabled
        } else if active.is_some_and(|lease| lease.phase == Some(Phase::QueuedForDelivery)) {
            RecoveryPhase::Saving
        } else if active.is_some_and(|lease| lease.phase == Some(Phase::Reading))
            || self.live.history_status(sensor) == Some(HistoryStatus::Reading)
        {
            RecoveryPhase::Reading
        } else if self
            .live
            .last_seen(sensor)
            .is_none_or(|seen| now as f64 - seen >= AVAILABILITY)
        {
            RecoveryPhase::Offline
        } else if retry_at.is_some() {
            RecoveryPhase::Backoff
        } else {
            RecoveryPhase::Waiting
        };
        Ok(HistoryRecovery {
            phase,
            gaps,
            manual,
            can_sync: manual
                && state.manual_retry_available(now)
                && !matches!(phase, RecoveryPhase::Reading | RecoveryPhase::Saving),
            last_result: if state.deferred {
                Some("deferred")
            } else {
                state.outcome.as_ref().map(Outcome::label)
            },
            retry_at,
        })
    }

    pub(crate) async fn retry_history(
        &self,
        view: Uuid,
        revision: u64,
        sensor: &str,
        now: i64,
    ) -> anyhow::Result<bool> {
        let _guard = self.order.lock().await;
        if self.collector_history(sensor) != Some(true) || !self.live.records(sensor) {
            return Ok(false);
        }
        let mut state = self.recovery_state(sensor).await?;
        if !state.manual_retry_available(now)
            || self.live.history_status(sensor) == Some(HistoryStatus::Reading)
            || !self.views.shows_gaps(view, revision, sensor, now)
        {
            return Ok(false);
        }
        #[cfg(target_os = "macos")]
        let local = if self.local_sync.load(Ordering::Relaxed) {
            if self.live.history_supported(sensor) != Some(true) {
                return Ok(false);
            }
            let Some(gaps) = self.views.gaps(view, Some(revision), sensor, now) else {
                return Ok(false);
            };
            Some(LocalRetry {
                view,
                expires: now + MANUAL_RETRY_SECONDS,
                gaps,
            })
        } else {
            None
        };
        state.last_manual_retry = Some(now);
        state.next = state.next.min(now);
        self.save_state(sensor, &state, now).await?;
        #[cfg(target_os = "macos")]
        if let Some(job) = local {
            let mut queue = self.local_retries.lock().unwrap();
            queue.retain(|_, job| job.expires > now);
            queue.insert(sensor.to_owned(), job);
        }
        Ok(true)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn enable_local_sync(&self) {
        self.local_sync.store(true, Ordering::Relaxed);
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn take_local_retry(&self, sensor: &str, now: i64) -> Vec<Gap> {
        let Some(job) = self.local_retries.lock().unwrap().remove(sensor) else {
            return Vec::new();
        };
        if job.expires <= now {
            return Vec::new();
        }
        let Some(visible) = self.views.gaps(job.view, None, sensor, now) else {
            return Vec::new();
        };
        job.gaps
            .into_iter()
            .filter(|gap| {
                visible
                    .iter()
                    .any(|shown| shown.covers_slots(*gap, self.interval))
            })
            .collect()
    }

    #[cfg(target_os = "macos")]
    pub(crate) async fn finish_local_retry(
        &self,
        sensor: &str,
        added: Option<u64>,
        gaps: &[Gap],
        now: i64,
    ) -> anyhow::Result<()> {
        let _guard = self.order.lock().await;
        let mut state = self.recovery_state(sensor).await?;
        let missing: i64 = gaps.iter().map(|gap| gap.slots(self.interval)).sum();
        state.outcome = Some(match added {
            None => Outcome::Failed,
            Some(0) => Outcome::Empty,
            Some(added) if added >= missing as u64 => Outcome::Complete,
            Some(_) => Outcome::Partial,
        });
        self.save_state(sensor, &state, now).await
    }

    pub(crate) fn update_view(
        &self,
        view: Uuid,
        revision: u64,
        demand: Option<(&str, Vec<Gap>)>,
        now: i64,
    ) {
        self.views.update(
            view,
            revision,
            demand.filter(|(sensor, gaps)| {
                !gaps.is_empty() && normalized(sensor) && self.live.records(sensor)
            }),
            now,
        );
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn visible_gap(&self, sensor: &str, now: i64) -> Option<Gap> {
        self.views.demand(now).newest(sensor)
    }

    async fn states(&self) -> anyhow::Result<HashMap<String, Recovery>> {
        self.store
            .recovery_states()
            .await?
            .into_iter()
            .map(|(sensor, state)| Ok((sensor, serde_json::from_str(&state)?)))
            .collect()
    }

    #[cfg(target_vendor = "apple")]
    pub(crate) async fn gap(&self, sensor: &str, now: i64) -> anyhow::Result<Option<i64>> {
        let oldest = now - memory::MOST * 60;
        let from = self
            .store
            .memory_read(sensor)
            .await?
            .unwrap_or(0)
            .max(oldest);
        let times = self.store.times(sensor, from).await?;
        Ok(memory::first_gap(&times, from, now, self.interval))
    }

    pub(crate) async fn forget(&self, sensor: &str, at: f64) -> anyhow::Result<()> {
        let _guard = self.order.lock().await;
        self.store.forget_at(sensor, at).await?;
        self.live.forget(sensor);
        Ok(())
    }

    pub(crate) async fn save_local(&self, now: f64) -> anyhow::Result<()> {
        let _guard = self.order.lock().await;
        let observations = self
            .live
            .readings()
            .into_iter()
            .filter(|r| now - r.seen < self.interval as f64)
            .map(|r| observation(r, self.interval))
            .collect::<Vec<_>>();
        if !observations.is_empty() {
            self.store
                .commit_ingestion(Write {
                    observations,
                    history: false,
                    received_at: now as i64,
                    receipt: None,
                    state: None,
                    checkpoint: None,
                })
                .await?;
        }
        Ok(())
    }

    /// Whether to take the stored records of an air monitor. It gives each
    /// only once, so none are taken while the store has trouble.
    #[cfg(any(test, target_os = "linux", target_vendor = "apple"))]
    pub(crate) fn takes_records(&self) -> bool {
        self.unsaved.lock().unwrap().is_empty()
    }

    /// Saves records of an air monitor on the local radio, with those that
    /// could not be saved before.
    #[cfg(any(test, target_os = "linux", target_vendor = "apple"))]
    pub(crate) async fn save_records(&self, records: Vec<Reading>) -> anyhow::Result<u64> {
        let _guard = self.order.lock().await;
        let records = {
            let mut unsaved = self.unsaved.lock().unwrap();
            unsaved.extend(records);
            unsaved.clone()
        };
        if records.is_empty() {
            return Ok(0);
        }
        let added = self
            .commit_records(records, None, crate::live::now() as i64)
            .await?;
        self.unsaved.lock().unwrap().clear();
        Ok(added)
    }

    async fn commit_records(
        &self,
        records: Vec<Reading>,
        receipt: Option<Receipt>,
        now: i64,
    ) -> anyhow::Result<u64> {
        let mut observations = HashMap::new();
        for reading in records {
            let forgotten = self.store.forgotten_at(&reading.sensor).await?;
            if self.live.records(&reading.sensor) && forgotten.is_none_or(|at| reading.seen > at) {
                let row = observation(reading, self.interval);
                observations.insert((row.sample.sensor.clone(), row.sample.ts), row);
            }
        }
        let added = self
            .store
            .commit_ingestion(Write {
                observations: observations.into_values().collect(),
                history: true,
                received_at: now,
                receipt,
                state: None,
                checkpoint: None,
            })
            .await?;
        self.live.history_rows.fetch_add(added, Ordering::Relaxed);
        Ok(added)
    }

    #[cfg(target_vendor = "apple")]
    pub(crate) async fn local_history(
        &self,
        sensor: &str,
        started: f64,
        asked: i64,
        slots: &[Option<(f64, f64)>],
        gap: i64,
    ) -> anyhow::Result<(u64, bool)> {
        let _guard = self.order.lock().await;
        let cutoff = self.store.forgotten_at(sensor).await?;
        if cutoff.is_some_and(|at| started <= at) {
            return Ok((0, false));
        }
        let covered = covers(slots.len(), asked, gap);
        let added = self
            .store
            .commit_ingestion(Write {
                observations: history_rows(sensor, slots, asked, self.interval, cutoff),
                history: true,
                received_at: crate::live::now() as i64,
                receipt: None,
                state: None,
                checkpoint: covered.then(|| (sensor.to_owned(), asked)),
            })
            .await?;
        self.live.history_rows.fetch_add(added, Ordering::Relaxed);
        Ok((added, covered))
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) async fn local_visible_history(
        &self,
        sensor: &str,
        started: f64,
        asked: i64,
        slots: &[Option<(f64, f64)>],
        gaps: &[Gap],
    ) -> anyhow::Result<u64> {
        let _guard = self.order.lock().await;
        let cutoff = self.store.forgotten_at(sensor).await?;
        if cutoff.is_some_and(|at| started <= at) {
            return Ok(0);
        }
        let mut observations = history_rows(sensor, slots, asked, self.interval, cutoff);
        observations.retain(|row| gaps.iter().any(|gap| gap.contains(row.sample.ts)));
        let added = self
            .store
            .commit_ingestion(Write {
                observations,
                history: true,
                received_at: crate::live::now() as i64,
                receipt: None,
                state: None,
                checkpoint: None,
            })
            .await?;
        self.live.history_rows.fetch_add(added, Ordering::Relaxed);
        Ok(added)
    }

    pub async fn poll(&self, owner: &str, poll: Poll, now: i64) -> Result<Jobs, Reject> {
        if poll.devices.len() > MAX_SENSORS
            || poll
                .devices
                .iter()
                .any(|d| !normalized(&d.sensor) || !valid_time(d.seen, now, RETRY_AGE))
        {
            return Err(Reject::Invalid("invalid sensor availability"));
        }
        let _guard = self.order.lock().await;
        for device in &poll.devices {
            self.live
                .note_history_supported(&device.sensor, device.model.has_history());
        }
        if poll.scanning {
            let mut enabled = self.collector_history.write().unwrap();
            for device in &poll.devices {
                enabled.insert(device.sensor.clone(), device.history);
            }
        }
        let mut states = self.states().await?;
        let demand = self.views.demand(now);
        let available: HashMap<_, _> = poll
            .devices
            .iter()
            .filter(|device| {
                poll.scanning
                    && device.history
                    && device.model.has_history()
                    && now as f64 - device.seen < AVAILABILITY
                    && self.live.records(&device.sensor)
            })
            .map(|device| (device.sensor.as_str(), device))
            .collect();
        let mut assignment = None;
        let mut busy = false;
        for (sensor, state) in &mut states {
            if !self.live.records(sensor) {
                continue;
            }
            if let Some(lease) = &mut state.lease
                && lease.owner == owner
            {
                if lease.assignment.expires_at <= now {
                    state.expired_attempt = state.lease.take();
                    failed(state, Outcome::Expired, now);
                    self.save_state(sensor, state, now).await?;
                } else if lease.visible_until.is_none() {
                    // Pending assignments from before visible recovery did
                    // not have a bounded write range.
                    state.lease = None;
                    self.save_state(sensor, state, now).await?;
                } else if let Some(progress) = &poll.progress
                    && progress.attempt_id == lease.assignment.attempt_id
                {
                    if lease.phase != Some(progress.phase) {
                        lease.phase = Some(progress.phase);
                        self.save_state(sensor, state, now).await?;
                    }
                    busy = true;
                } else if lease.phase.is_none()
                    && (!available.contains_key(sensor.as_str())
                        || !lease.assignment.can_start(now)
                        || !demand.still_visible(sensor, lease.gaps(), self.interval))
                {
                    // Release an unstarted job if its missing samples are
                    // no longer fully visible or its device has gone silent.
                    state.expired_attempt = state.lease.take();
                    self.save_state(sensor, state, now).await?;
                } else {
                    busy = true;
                    if poll.scanning && lease.phase.is_none() && lease.assignment.can_start(now) {
                        assignment = Some(lease.assignment.clone());
                    }
                }
            }
        }
        if poll.scanning && !busy {
            let mut candidates = available
                .values()
                .filter_map(|device| demand.newest(&device.sensor).map(|gap| (*device, gap)))
                .collect::<Vec<_>>();
            let manual = |sensor: &str| {
                states
                    .get(sensor)
                    .is_some_and(|state| state.recent_manual_retry(now))
            };
            candidates.sort_by(|(a, ga), (b, gb)| {
                manual(&b.sensor)
                    .cmp(&manual(&a.sensor))
                    .then_with(|| gb.from.cmp(&ga.from))
                    .then_with(|| a.sensor.cmp(&b.sensor))
            });
            for (device, gap) in candidates {
                let state = states.entry(device.sensor.clone()).or_default();
                if state.next > now
                    || state.lease.is_some()
                    || self
                        .store
                        .forgotten_at(&device.sensor)
                        .await?
                        .is_some_and(|cutoff| device.seen <= cutoff)
                {
                    continue;
                }
                // A failed wider read falls back to the newest gap on retry.
                let additional_gaps = if state.failures == 0 {
                    demand.batch(&device.sensor, now, self.interval)
                } else {
                    Vec::new()
                };
                let oldest = additional_gaps.last().copied().unwrap_or(gap);
                let job = Assignment {
                    job_id: state.retry_job.take().unwrap_or_else(Uuid::new_v4),
                    attempt_id: Uuid::new_v4(),
                    sensor: device.sensor.clone(),
                    model: device.model,
                    minutes: oldest.minutes(now),
                    expires_at: now + LEASE_SECONDS,
                    accepts_deferred: true,
                };
                state.expired_attempt = None;
                state.lease = Some(Lease {
                    assignment: job.clone(),
                    owner: owner.to_owned(),
                    issued_at: now,
                    requested_gap: gap.from,
                    visible_until: Some(gap.to),
                    additional_gaps,
                    phase: None,
                });
                self.save_state(&device.sensor, state, now).await?;
                assignment = Some(job);
                break;
            }
        }
        self.live.note_collector(poll.scanning, now);
        self.publish(&states, &demand, |sensor| available.contains_key(sensor));
        Ok(Jobs {
            assignment,
            check_after_seconds: POLL_SECONDS,
            accepts_records: true,
        })
    }

    async fn save_state(&self, sensor: &str, state: &Recovery, now: i64) -> anyhow::Result<()> {
        self.store
            .commit_ingestion(Write {
                observations: Vec::new(),
                history: false,
                received_at: now,
                receipt: None,
                state: Some((sensor.to_owned(), serde_json::to_string(state)?)),
                checkpoint: None,
            })
            .await?;
        Ok(())
    }

    fn publish(
        &self,
        states: &HashMap<String, Recovery>,
        demand: &Demand,
        available: impl Fn(&str) -> bool,
    ) {
        self.live.set_remote_history_statuses(
            states
                .iter()
                .filter_map(|(id, state)| {
                    let status = match &state.lease {
                        Some(lease) if lease.phase == Some(Phase::Reading) => {
                            HistoryStatus::Reading
                        }
                        _ if available(id) && demand.newest(id).is_some() => HistoryStatus::Waiting,
                        _ => return None,
                    };
                    Some((id.clone(), status))
                })
                .collect(),
        );
    }

    pub async fn ingest(&self, owner: &str, raw: &[u8], now: i64) -> Result<Ack, Reject> {
        if raw.len() > BODY_LIMIT {
            return Err(Reject::Invalid("batch exceeds the size limit"));
        }
        let batch: Batch =
            serde_json::from_slice(raw).map_err(|_| Reject::Invalid("invalid batch"))?;
        let id = batch.id.to_string();
        let digest = hex::encode(Sha256::digest(raw));
        let _guard = self.order.lock().await;
        if let Some((saved, added)) = self.store.receipt(owner, &id).await? {
            if saved != digest {
                return Err(Reject::Conflict(
                    "message ID already used with a different payload",
                ));
            }
            return Ok(Ack {
                added_history_rows: added as u64,
            });
        }
        let receipt = Some(Receipt {
            collector: owner.to_owned(),
            id,
            digest,
            prune_before: now - RECEIPT_AGE,
        });
        match batch.payload {
            Payload::Live { readings } => {
                if readings.is_empty()
                    || readings.len() > MAX_SENSORS
                    || readings.iter().any(|r| {
                        !normalized(&r.sensor)
                            || !valid_time(r.seen, now, RETRY_AGE)
                            || !valid_reading(r.temperature, r.humidity)
                            || r.battery.is_some_and(|b| b > 100)
                    })
                {
                    return Err(Reject::Invalid("invalid or expired live readings"));
                }
                let mut observations = HashMap::<_, Observation>::new();
                let mut accepted = Vec::new();
                for mut reading in readings {
                    if self.live.ignores(&reading.sensor)
                        || self
                            .store
                            .forgotten_at(&reading.sensor)
                            .await?
                            .is_some_and(|cutoff| reading.seen <= cutoff)
                    {
                        continue;
                    }
                    reading.name.clone_from(&reading.sensor);
                    if self.live.records(&reading.sensor) {
                        let row = observation(reading.clone(), self.interval);
                        let key = (reading.sensor.clone(), row.sample.ts);
                        let newest = observations.entry(key).or_insert_with(|| row.clone());
                        if row.observed_at > newest.observed_at {
                            *newest = row;
                        }
                    }
                    accepted.push(reading);
                }
                self.store
                    .commit_ingestion(Write {
                        observations: observations.into_values().collect(),
                        history: false,
                        received_at: now,
                        receipt,
                        state: None,
                        checkpoint: None,
                    })
                    .await?;
                for reading in accepted {
                    self.live.merge(reading);
                }
                Ok(Ack {
                    added_history_rows: 0,
                })
            }
            Payload::Records { readings } => {
                if readings.is_empty()
                    || readings.len() > MAX_SENSORS
                    || readings.iter().any(|r| {
                        !normalized(&r.sensor)
                            || !valid_time(r.seen, now, RECORD_AGE)
                            || !valid_reading(r.temperature, r.humidity)
                    })
                {
                    return Err(Reject::Invalid("invalid stored records"));
                }
                Ok(Ack {
                    added_history_rows: self.commit_records(readings, receipt, now).await?,
                })
            }
            Payload::History {
                job_id,
                sensor,
                report,
            } => {
                let mut states = self.states().await?;
                let state = states
                    .get_mut(&sensor)
                    .ok_or(Reject::Conflict("recovery job is no longer active"))?;
                let lease = state
                    .lease
                    .as_ref()
                    .or(state.expired_attempt.as_ref())
                    .filter(|l| {
                        l.owner == owner
                            && l.assignment.job_id == job_id
                            && l.assignment.attempt_id == batch.id
                    })
                    .ok_or(Reject::Conflict("recovery attempt was superseded"))?;
                if !self.live.records(&sensor) {
                    return Err(Reject::Conflict(
                        "history recovery is disabled for this sensor",
                    ));
                }
                let cutoff = self.store.forgotten_at(&sensor).await?;
                if lease.visible_until.is_none() {
                    return Err(Reject::Conflict("recovery job had no visible range"));
                }
                let mut observations = Vec::new();
                match report {
                    Report::Decoded { asked_at, slots } => {
                        if !valid_time(asked_at as f64, now, RETRY_AGE)
                            || asked_at < lease.issued_at - FUTURE_SKEW
                            || asked_at > lease.assignment.expires_at
                            || cutoff.is_some_and(|at| (asked_at as f64) <= at)
                            || slots.len() > lease.assignment.minutes as usize
                            || slots.iter().flatten().any(|&(t, h)| !valid_reading(t, h))
                        {
                            return Err(Reject::Invalid(
                                "invalid, expired, or incomplete history metadata",
                            ));
                        }
                        observations =
                            history_rows(&sensor, &slots, asked_at, self.interval, cutoff);
                        observations
                            .retain(|row| lease.gaps().any(|gap| gap.contains(row.sample.ts)));
                        if slots.is_empty() {
                            failed(state, Outcome::Empty, now);
                        } else if observations.len() as i64
                            == lease
                                .gaps()
                                .map(|gap| gap.slots(self.interval))
                                .sum::<i64>()
                            && !observations.is_empty()
                        {
                            succeeded(state, Outcome::Complete, now + memory::PARTIAL_COOLDOWN);
                        } else if slots.len() < lease.assignment.minutes as usize {
                            failed(state, Outcome::Short, now);
                        } else if observations.is_empty() {
                            failed(state, Outcome::Empty, now);
                        } else {
                            succeeded(state, Outcome::Partial, now + memory::PARTIAL_COOLDOWN);
                        }
                    }
                    Report::Failed => failed(state, Outcome::Failed, now),
                    Report::Unsupported => failed(state, Outcome::Unsupported, now),
                    Report::Deferred => {
                        state.deferred = true;
                        state.next = now + memory::PARTIAL_COOLDOWN;
                        state.retry_job = Some(lease.assignment.job_id);
                        state.lease = None;
                    }
                }
                state.expired_attempt = None;
                let failed = matches!(state.outcome, Some(Outcome::Failed | Outcome::Unsupported));
                let added = self
                    .store
                    .commit_ingestion(Write {
                        observations,
                        history: true,
                        received_at: now,
                        receipt,
                        state: Some((
                            sensor.clone(),
                            serde_json::to_string(state).map_err(anyhow::Error::from)?,
                        )),
                        checkpoint: None,
                    })
                    .await?;
                if state.deferred {
                    self.live.history_deferred.fetch_add(1, Ordering::Relaxed);
                } else if failed {
                    self.live.history_errors.fetch_add(1, Ordering::Relaxed);
                } else {
                    self.live.history_reads.fetch_add(1, Ordering::Relaxed);
                }
                self.live.history_rows.fetch_add(added, Ordering::Relaxed);
                self.live.clear_history_status(&sensor);
                Ok(Ack {
                    added_history_rows: added,
                })
            }
        }
    }
}

fn failed(state: &mut Recovery, outcome: Outcome, now: i64) {
    state.deferred = false;
    state.failures = state.failures.saturating_add(1);
    state.next = now + memory::retry_delay(state.failures);
    state.outcome = Some(outcome);
    if let Some(lease) = state.lease.take() {
        state.retry_job = Some(lease.assignment.job_id);
    } else if let Some(lease) = &state.expired_attempt {
        state.retry_job = Some(lease.assignment.job_id);
    }
}

fn succeeded(state: &mut Recovery, outcome: Outcome, next: i64) {
    state.deferred = false;
    state.failures = 0;
    state.next = next;
    state.outcome = Some(outcome);
    state.lease = None;
    state.retry_job = None;
}

fn normalized(id: &str) -> bool {
    id.len() == 4
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

fn valid_time(at: f64, now: i64, age: i64) -> bool {
    ((now - age) as f64..=(now + FUTURE_SKEW) as f64).contains(&at) && at > 0.0
}

fn valid_reading(temperature: f64, humidity: f64) -> bool {
    (-50.0..=100.0).contains(&temperature) && (0.0..=100.0).contains(&humidity)
}

fn observation(r: Reading, interval: i64) -> Observation {
    let ts = r.seen as i64;
    Observation {
        sample: Sample {
            sensor: r.sensor,
            ts: ts - ts.rem_euclid(interval),
            temperature: r.temperature,
            humidity: r.humidity,
            co2: r.co2,
            battery: r.battery,
            rssi: r.rssi,
        },
        observed_at: r.seen,
    }
}

fn history_rows(
    sensor: &str,
    slots: &[Option<(f64, f64)>],
    asked: i64,
    interval: i64,
    cutoff: Option<f64>,
) -> Vec<Observation> {
    memory::samples(sensor, slots, asked, interval)
        .into_iter()
        .filter(|s| cutoff.is_none_or(|at| (s.ts as f64) >= at))
        .map(|sample| Observation {
            observed_at: sample.ts as f64,
            sample,
        })
        .collect()
}

#[cfg(target_vendor = "apple")]
fn covers(slots: usize, asked: i64, gap: i64) -> bool {
    slots != 0 && asked - asked.rem_euclid(60) - (slots as i64 - 1) * 60 <= gap + 60
}

#[cfg(test)]
mod tests;
