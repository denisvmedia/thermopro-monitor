//! Server-owned persistence and recovery planning. The radio only executes a
//! bounded read and reports the slots it actually got.

use std::{collections::HashMap, sync::Arc, sync::atomic::Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::{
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
const RECEIPT_AGE: i64 = RETRY_AGE + 3600;
const LEASE_SECONDS: i64 = 600;
const BLE_SECONDS: i64 = 210;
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
    phase: Option<Phase>,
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

#[derive(Default, Deserialize, Serialize)]
struct Recovery {
    next: i64,
    failures: u32,
    day_read: bool,
    lease: Option<Lease>,
    #[serde(default)]
    expired_attempt: Option<Lease>,
    #[serde(default)]
    retry_job: Option<Uuid>,
    outcome: Option<Outcome>,
}

pub struct Ingestion {
    store: Arc<Store>,
    live: Arc<Live>,
    interval: i64,
    // Both the native app and the server open one owner per main store.
    // Order planning, delivery and forget across concurrent calls.
    order: Mutex<()>,
}

impl Ingestion {
    pub(crate) fn new(store: Arc<Store>, live: Arc<Live>, interval: i64) -> Arc<Self> {
        Arc::new(Self {
            store,
            live,
            interval,
            order: Mutex::new(()),
        })
    }

    async fn states(&self) -> anyhow::Result<HashMap<String, Recovery>> {
        self.store
            .recovery_states()
            .await?
            .into_iter()
            .map(|(sensor, state)| Ok((sensor, serde_json::from_str(&state)?)))
            .collect()
    }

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
        let mut states = self.states().await?;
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
                } else if let Some(progress) = &poll.progress
                    && progress.attempt_id == lease.assignment.attempt_id
                {
                    if lease.phase != Some(progress.phase) {
                        lease.phase = Some(progress.phase);
                        self.save_state(sensor, state, now).await?;
                    }
                    busy = true;
                } else {
                    busy = true;
                    if poll.scanning && lease.phase.is_none() && lease.assignment.can_start(now) {
                        assignment = Some(lease.assignment.clone());
                    }
                }
            }
        }
        if poll.scanning && !busy {
            let mut candidates = poll
                .devices
                .into_iter()
                .filter(|d| {
                    d.history
                        && d.model.has_history()
                        && now as f64 - d.seen < AVAILABILITY
                        && self.live.records(&d.sensor)
                })
                .collect::<Vec<_>>();
            candidates.sort_by_key(|d| {
                (
                    states.get(&d.sensor).is_some_and(|s| s.day_read),
                    d.sensor.clone(),
                )
            });
            for device in candidates {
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
                let Some(gap) = self.gap(&device.sensor, now).await? else {
                    state.next = now + memory::CHECK_AGAIN;
                    self.save_state(&device.sensor, state, now).await?;
                    continue;
                };
                let (minutes, _) = memory::count(gap, now, !state.day_read);
                let job = Assignment {
                    job_id: state.retry_job.take().unwrap_or_else(Uuid::new_v4),
                    attempt_id: Uuid::new_v4(),
                    sensor: device.sensor.clone(),
                    model: device.model,
                    minutes,
                    expires_at: now + LEASE_SECONDS,
                };
                state.expired_attempt = None;
                state.lease = Some(Lease {
                    assignment: job.clone(),
                    owner: owner.to_owned(),
                    issued_at: now,
                    requested_gap: gap,
                    phase: None,
                });
                self.save_state(&device.sensor, state, now).await?;
                assignment = Some(job);
                break;
            }
        }
        self.live.note_collector(poll.scanning, now);
        self.publish(&states);
        Ok(Jobs {
            assignment,
            check_after_seconds: POLL_SECONDS,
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

    fn publish(&self, states: &HashMap<String, Recovery>) {
        self.live.set_remote_history_statuses(
            states
                .iter()
                .filter_map(|(id, state)| {
                    let status = match &state.lease {
                        Some(lease) if lease.phase == Some(Phase::Reading) => {
                            HistoryStatus::Reading
                        }
                        Some(_) => HistoryStatus::Waiting,
                        None if state
                            .outcome
                            .as_ref()
                            .is_some_and(|result| !matches!(result, Outcome::Complete)) =>
                        {
                            HistoryStatus::Waiting
                        }
                        None => return None,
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
                let mut observations = Vec::new();
                let mut checkpoint = None;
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
                        if covers(slots.len(), asked_at, lease.requested_gap) {
                            checkpoint = Some((sensor.clone(), asked_at));
                            succeeded(state, Outcome::Complete, now + memory::COMPLETE_COOLDOWN);
                        } else if slots.is_empty() {
                            failed(state, Outcome::Empty, now);
                        } else if slots.len() < lease.assignment.minutes as usize {
                            state.day_read = true;
                            failed(state, Outcome::Short, now);
                        } else {
                            succeeded(state, Outcome::Partial, now + memory::PARTIAL_COOLDOWN);
                        }
                    }
                    Report::Failed => failed(state, Outcome::Failed, now),
                    Report::Unsupported => failed(state, Outcome::Unsupported, now),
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
                            sensor,
                            serde_json::to_string(state).map_err(anyhow::Error::from)?,
                        )),
                        checkpoint,
                    })
                    .await?;
                if failed {
                    self.live.history_errors.fetch_add(1, Ordering::Relaxed);
                } else {
                    self.live.history_reads.fetch_add(1, Ordering::Relaxed);
                }
                self.live.history_rows.fetch_add(added, Ordering::Relaxed);
                self.publish(&states);
                Ok(Ack {
                    added_history_rows: added,
                })
            }
        }
    }
}

fn failed(state: &mut Recovery, outcome: Outcome, now: i64) {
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
    state.failures = 0;
    state.day_read = true;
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

fn covers(slots: usize, asked: i64, gap: i64) -> bool {
    slots != 0 && asked - asked.rem_euclid(60) - (slots as i64 - 1) * 60 <= gap + 60
}

#[cfg(test)]
mod tests;
