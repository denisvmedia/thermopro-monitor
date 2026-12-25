//! The split collector's only database is its durable HTTP outbox.

use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, StatusCode, Url};
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::{
    ingestion::{
        self, Ack, Assignment, Available, Batch, Jobs, Model, Payload, Phase, Poll, Progress,
        Report,
    },
    live,
    model::Reading,
};

const MAX_SPOOL_BYTES: i64 = 64 * 1024 * 1024;
const MAX_DEVICES: usize = 256;

#[derive(Default)]
struct Radio {
    scanning: bool,
    devices: HashMap<String, Available>,
    assignment: Option<Assignment>,
    progress: Option<Progress>,
}

pub struct Collector {
    url: Url,
    id: String,
    token: String,
    client: Client,
    spool: Spool,
    radio: Mutex<Radio>,
    check: Notify,
    send: Notify,
    accepts_records: AtomicBool,
    lost: AtomicU64,
    rejected: AtomicU64,
}

impl Collector {
    pub async fn open(server: &str, id: String, token: String, path: &Path) -> Result<Arc<Self>> {
        ensure!(valid_identity(&id), "invalid collector identity");
        ensure!(
            valid_token(&token),
            "collector token must be at least 32 visible ASCII characters"
        );
        let url = Url::parse(&format!("{}/", server.trim_end_matches('/')))?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "invalid collector server URL"
        );
        let spool = Spool::open(path, &id).await?;
        let progress = spool.pending_history().await?.map(|attempt_id| Progress {
            attempt_id,
            phase: Phase::QueuedForDelivery,
        });
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(90))
            .build()?;
        Ok(Arc::new(Self {
            url,
            id,
            token,
            client,
            spool,
            radio: Mutex::new(Radio {
                progress,
                ..Radio::default()
            }),
            check: Notify::new(),
            send: Notify::new(),
            accepts_records: AtomicBool::new(false),
            lost: AtomicU64::new(0),
            rejected: AtomicU64::new(0),
        }))
    }

    pub fn start(self: &Arc<Self>) {
        tokio::spawn(self.clone().deliver());
        tokio::spawn(self.clone().plan());
    }

    pub fn set_adapter(&self, scanning: bool) {
        let mut radio = self.radio.lock().unwrap();
        if radio.scanning != scanning {
            radio.scanning = scanning;
            if !scanning {
                radio.devices.clear();
                radio.assignment = None;
            }
            self.check.notify_one();
        }
    }

    pub async fn observe(&self, reading: Reading, model: Model, allow_history: bool) {
        let seen = reading.seen;
        {
            let mut radio = self.radio.lock().unwrap();
            let id = &reading.sensor;
            let changed = radio.devices.get(id).is_none_or(|d| {
                seen - d.seen >= ingestion::AVAILABILITY
                    || d.model != model
                    || d.history != allow_history
            });
            if changed {
                radio
                    .devices
                    .retain(|_, d| seen - d.seen < ingestion::AVAILABILITY);
                self.check.notify_one();
            }
            if radio.devices.contains_key(id) || radio.devices.len() < MAX_DEVICES {
                radio.devices.insert(
                    id.clone(),
                    Available {
                        sensor: id.clone(),
                        model,
                        history: allow_history,
                        seen,
                    },
                );
            }
        }
        let batch = Batch {
            id: Uuid::new_v4(),
            payload: Payload::Live {
                readings: vec![reading],
            },
        };
        self.enqueue(batch, false).await;
    }

    /// Whether to take the stored records of an air monitor. It gives each only
    /// once, and an older server would refuse them.
    pub fn takes_records(&self) -> bool {
        self.accepts_records.load(Ordering::Relaxed)
    }

    /// Queues stored records of an air monitor.
    pub async fn save_records(&self, readings: Vec<Reading>) {
        let batch = Batch {
            id: Uuid::new_v4(),
            payload: Payload::Records { readings },
        };
        // Few and small, and there is no way to get them again: they go with
        // the live readings, not after them.
        self.enqueue(batch, false).await;
    }

    pub fn take_assignment(&self, sensor: &str, model: Model, now: i64) -> Option<Assignment> {
        let mut radio = self.radio.lock().unwrap();
        if radio.progress.is_some() {
            return None;
        }
        let assignment = radio.assignment.as_ref()?;
        if !assignment.can_start(now) {
            radio.assignment = None;
            return None;
        }
        if assignment.sensor != sensor || assignment.model != model {
            return None;
        }
        let assignment = radio.assignment.take()?;
        radio.progress = Some(Progress {
            attempt_id: assignment.attempt_id,
            phase: Phase::Reading,
        });
        self.check.notify_one();
        Some(assignment)
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn yield_history(&self) {
        let mut radio = self.radio.lock().unwrap();
        radio.assignment = None;
        for device in radio.devices.values_mut() {
            device.history = false;
        }
        self.check.notify_one();
    }

    pub async fn finish(&self, assignment: Assignment, report: Report) {
        let id = assignment.attempt_id;
        {
            self.radio.lock().unwrap().progress = Some(Progress {
                attempt_id: id,
                phase: Phase::QueuedForDelivery,
            });
        }
        let batch = Batch {
            id,
            payload: Payload::History {
                job_id: assignment.job_id,
                sensor: assignment.sensor,
                report,
            },
        };
        if !self.enqueue(batch, true).await {
            self.clear_progress(id);
        }
        self.check.notify_one();
    }

    fn clear_progress(&self, id: Uuid) {
        let mut radio = self.radio.lock().unwrap();
        if radio.progress.as_ref().is_some_and(|p| p.attempt_id == id) {
            radio.progress = None;
            self.check.notify_one();
        }
    }

    async fn enqueue(&self, batch: Batch, history: bool) -> bool {
        match self.spool.push(batch, history, live::now() as i64).await {
            Ok(()) => {
                self.send.notify_one();
                true
            }
            Err(error) => {
                let lost = self.lost.fetch_add(1, Ordering::Relaxed) + 1;
                if lost.is_power_of_two() {
                    tracing::warn!(lost, "collector could not queue a message: {error:#}");
                }
                false
            }
        }
    }

    fn request(&self, endpoint: &str) -> reqwest::RequestBuilder {
        self.client
            .post(self.url.join(endpoint).expect("fixed endpoint"))
            .header("X-Thermopro-Collector", &self.id)
            .bearer_auth(&self.token)
    }

    async fn plan(self: Arc<Self>) {
        let mut delay = ingestion::POLL_SECONDS;
        let mut had_error = false;
        loop {
            let poll = {
                let mut radio = self.radio.lock().unwrap();
                let now = live::now();
                radio
                    .devices
                    .retain(|_, d| now - d.seen < ingestion::AVAILABILITY);
                Poll {
                    scanning: radio.scanning,
                    devices: radio.devices.values().cloned().collect(),
                    progress: radio.progress.clone(),
                }
            };
            let answer = async {
                let answer = self
                    .request("internal/collector/v1/jobs")
                    .json(&poll)
                    .send()
                    .await?
                    .error_for_status()?
                    .json::<Jobs>()
                    .await?;
                Ok::<_, reqwest::Error>(answer)
            }
            .await;
            match answer {
                Ok(answer) => {
                    self.accepts_records
                        .store(answer.accepts_records, Ordering::Relaxed);
                    let mut radio = self.radio.lock().unwrap();
                    if radio.progress.is_none() && radio.scanning {
                        radio.assignment = answer.assignment;
                    }
                    delay = answer.check_after_seconds.clamp(1, 60);
                    had_error = false;
                }
                Err(error) => {
                    if !had_error {
                        tracing::warn!("collector could not poll for recovery jobs: {error}");
                    }
                    had_error = true;
                }
            }
            tokio::select! {
                () = self.check.notified() => {},
                () = tokio::time::sleep(Duration::from_secs(delay)) => {},
            }
        }
    }

    async fn deliver(self: Arc<Self>) {
        let mut backoff = 1;
        loop {
            match self.deliver_one(live::now() as i64).await {
                Ok(true) => backoff = 1,
                Ok(false) => {
                    tokio::select! {
                        () = self.send.notified() => {},
                        () = tokio::time::sleep(Duration::from_secs(15)) => {},
                    }
                }
                Err(error) => {
                    if backoff == 1 || backoff == 32 {
                        tracing::warn!("collector delivery is delayed: {error:#}");
                    }
                    tokio::time::sleep(Duration::from_secs(backoff)).await;
                    backoff = (backoff * 2).min(60);
                }
            }
        }
    }

    async fn deliver_one(&self, now: i64) -> Result<bool> {
        let expired = self.spool.expire(now).await?;
        for id in &expired {
            self.clear_progress(*id);
        }
        if !expired.is_empty() {
            self.lost.fetch_add(expired.len() as u64, Ordering::Relaxed);
            tracing::warn!(
                expired = expired.len(),
                "collector messages expired before delivery"
            );
        }
        let Some((id, payload)) = self.spool.next().await? else {
            return Ok(false);
        };
        let response = self
            .request("internal/collector/v1/batches")
            .header("Content-Type", "application/json")
            .body(payload)
            .send()
            .await?;
        let status = response.status();
        if status == StatusCode::OK {
            response
                .json::<Ack>()
                .await
                .context("invalid ingestion acknowledgment")?;
        } else if matches!(
            status,
            StatusCode::BAD_REQUEST
                | StatusCode::CONFLICT
                | StatusCode::PAYLOAD_TOO_LARGE
                | StatusCode::UNPROCESSABLE_ENTITY
        ) {
            self.rejected.fetch_add(1, Ordering::Relaxed);
            let reason = response.text().await.unwrap_or_default();
            tracing::warn!(%id, %status, %reason, "server permanently rejected a collector message");
        } else {
            bail!("ingestion returned {status}");
        }
        self.spool.remove(id).await?;
        self.clear_progress(id);
        Ok(true)
    }

    pub async fn metrics(&self) -> Result<String> {
        let (queued, bytes) = self.spool.size().await?;
        Ok(format!(
            "thermopro_collector_spool_messages {queued}\nthermopro_collector_spool_bytes {bytes}\nthermopro_collector_lost_total {}\nthermopro_collector_rejected_total {}\n",
            self.lost.load(Ordering::Relaxed),
            self.rejected.load(Ordering::Relaxed)
        ))
    }
}

pub fn valid_identity(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub fn valid_token(token: &str) -> bool {
    (32..=512).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}

struct Spool {
    pool: SqlitePool,
}

impl Spool {
    async fn open(path: &Path, id: &str) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        sqlx::query("PRAGMA max_page_count = 20480")
            .execute(&pool)
            .await?;
        sqlx::query("PRAGMA journal_size_limit = 4194304")
            .execute(&pool)
            .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS identity (slot INTEGER PRIMARY KEY, id TEXT NOT NULL)",
        )
        .execute(&pool)
        .await?;
        sqlx::query("INSERT INTO identity VALUES (1, ?) ON CONFLICT (slot) DO NOTHING")
            .bind(id)
            .execute(&pool)
            .await?;
        let saved: String = sqlx::query_scalar("SELECT id FROM identity WHERE slot = 1")
            .fetch_one(&pool)
            .await?;
        ensure!(saved == id, "the spool belongs to a different collector");
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS outbox (
            sequence INTEGER PRIMARY KEY, id TEXT UNIQUE NOT NULL, created BIGINT NOT NULL,
            history BOOLEAN NOT NULL, payload BLOB NOT NULL
        )",
        )
        .execute(&pool)
        .await?;
        sqlx::query("CREATE INDEX IF NOT EXISTS outbox_created ON outbox (created)")
            .execute(&pool)
            .await?;
        sqlx::query("CREATE INDEX IF NOT EXISTS outbox_live_first ON outbox (history, sequence)")
            .execute(&pool)
            .await?;
        sqlx::query("CREATE TABLE IF NOT EXISTS outbox_size (slot INTEGER PRIMARY KEY, bytes BIGINT NOT NULL)").execute(&pool).await?;
        sqlx::query("INSERT INTO outbox_size VALUES (1, (SELECT coalesce(sum(length(payload)), 0) FROM outbox))
            ON CONFLICT (slot) DO NOTHING").execute(&pool).await?;
        sqlx::query(
            "CREATE TRIGGER IF NOT EXISTS outbox_added AFTER INSERT ON outbox BEGIN
            UPDATE outbox_size SET bytes = bytes + length(new.payload) WHERE slot = 1; END",
        )
        .execute(&pool)
        .await?;
        sqlx::query(
            "CREATE TRIGGER IF NOT EXISTS outbox_removed AFTER DELETE ON outbox BEGIN
            UPDATE outbox_size SET bytes = bytes - length(old.payload) WHERE slot = 1; END",
        )
        .execute(&pool)
        .await?;
        Ok(Self { pool })
    }

    async fn push(&self, batch: Batch, history: bool, now: i64) -> Result<()> {
        let payload = serde_json::to_vec(&batch)?;
        ensure!(
            payload.len() <= ingestion::BODY_LIMIT,
            "collector payload exceeds the upload limit"
        );
        // A queued history result cannot use the space reserved for live samples.
        let limit = if history {
            MAX_SPOOL_BYTES - ingestion::BODY_LIMIT as i64
        } else {
            MAX_SPOOL_BYTES
        };
        let result = sqlx::query(
            "INSERT INTO outbox (id, created, history, payload)
            SELECT ?, ?, ?, ? FROM outbox_size WHERE slot = 1 AND bytes + ? <= ?",
        )
        .bind(batch.id.to_string())
        .bind(now)
        .bind(history)
        .bind(&payload)
        .bind(payload.len() as i64)
        .bind(limit)
        .execute(&self.pool)
        .await?;
        ensure!(result.rows_affected() == 1, "collector spool is full");
        Ok(())
    }

    async fn pending_history(&self) -> Result<Option<Uuid>> {
        let id: Option<String> =
            sqlx::query_scalar("SELECT id FROM outbox WHERE history ORDER BY sequence LIMIT 1")
                .fetch_optional(&self.pool)
                .await?;
        Ok(id.map(|s| Uuid::parse_str(&s)).transpose()?)
    }

    async fn next(&self) -> Result<Option<(Uuid, Vec<u8>)>> {
        let row: Option<(String, Vec<u8>)> =
            sqlx::query_as("SELECT id, payload FROM outbox ORDER BY history, sequence LIMIT 1")
                .fetch_optional(&self.pool)
                .await?;
        Ok(row
            .map(|(id, body)| Ok::<_, uuid::Error>((Uuid::parse_str(&id)?, body)))
            .transpose()?)
    }

    async fn expire(&self, now: i64) -> Result<Vec<Uuid>> {
        let ids: Vec<String> =
            sqlx::query_scalar("DELETE FROM outbox WHERE created < ? RETURNING id")
                .bind(now - ingestion::RETRY_AGE)
                .fetch_all(&self.pool)
                .await?;
        Ok(ids
            .iter()
            .map(|id| Uuid::parse_str(id))
            .collect::<Result<_, _>>()?)
    }

    async fn remove(&self, id: Uuid) -> Result<()> {
        sqlx::query("DELETE FROM outbox WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn size(&self) -> Result<(i64, i64)> {
        Ok(sqlx::query_as(
            "SELECT (SELECT count(*) FROM outbox), bytes FROM outbox_size WHERE slot = 1",
        )
        .fetch_one(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn spool_preserves_the_original_payload_until_ack_and_reopens_under_same_identity() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("spool.db");
        let spool = Spool::open(&path, "radio").await.unwrap();
        let id = Uuid::new_v4();
        let batch = Batch {
            id,
            payload: Payload::History {
                job_id: Uuid::new_v4(),
                sensor: "A1B2".into(),
                report: Report::Failed,
            },
        };
        let raw = serde_json::to_vec(&batch).unwrap();
        spool.push(batch, true, 1000).await.unwrap();
        assert_eq!(spool.next().await.unwrap(), Some((id, raw.clone())));
        drop(spool);
        assert!(Spool::open(&path, "other-radio").await.is_err());
        let spool = Spool::open(&path, "radio").await.unwrap();
        assert_eq!(spool.pending_history().await.unwrap(), Some(id));
        assert_eq!(spool.next().await.unwrap(), Some((id, raw)));
        spool.remove(id).await.unwrap();
        assert_eq!(spool.size().await.unwrap(), (0, 0));
    }

    #[tokio::test]
    async fn spool_enforces_capacity_and_expires_unsent_payloads() {
        let temp = tempfile::tempdir().unwrap();
        let spool = Spool::open(&temp.path().join("spool.db"), "radio")
            .await
            .unwrap();
        sqlx::query("UPDATE outbox_size SET bytes = ?")
            .bind(MAX_SPOOL_BYTES)
            .execute(&spool.pool)
            .await
            .unwrap();
        let batch = || Batch {
            id: Uuid::new_v4(),
            payload: Payload::Live {
                readings: Vec::new(),
            },
        };
        assert!(spool.push(batch(), false, 1000).await.is_err());
        sqlx::query("UPDATE outbox_size SET bytes = 0")
            .execute(&spool.pool)
            .await
            .unwrap();
        let queued = batch();
        let id = queued.id;
        spool.push(queued, false, 1000).await.unwrap();
        assert_eq!(
            spool.expire(1001 + ingestion::RETRY_AGE).await.unwrap(),
            [id]
        );
        assert_eq!(spool.size().await.unwrap(), (0, 0));
    }

    #[tokio::test]
    async fn a_live_observation_goes_ahead_of_an_older_history_result() {
        let temp = tempfile::tempdir().unwrap();
        let spool = Spool::open(&temp.path().join("spool.db"), "radio")
            .await
            .unwrap();
        let history = Batch {
            id: Uuid::new_v4(),
            payload: Payload::History {
                job_id: Uuid::new_v4(),
                sensor: "AB01".into(),
                report: Report::Failed,
            },
        };
        let history_id = history.id;
        spool.push(history, true, 1000).await.unwrap();
        let live = Batch {
            id: Uuid::new_v4(),
            payload: Payload::Live {
                readings: Vec::new(),
            },
        };
        let live_id = live.id;
        spool.push(live, false, 1001).await.unwrap();
        assert_eq!(spool.next().await.unwrap().unwrap().0, live_id);
        spool.remove(live_id).await.unwrap();
        assert_eq!(spool.next().await.unwrap().unwrap().0, history_id);
    }
}
