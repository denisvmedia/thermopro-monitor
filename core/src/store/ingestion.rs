use crate::model::Sample;

pub(super) const VERSION_TABLE: &str =
    "CREATE TABLE IF NOT EXISTS thermopro_schema (version INTEGER PRIMARY KEY)";

const V1: &[&str] = &[
    "ALTER TABLE samples ADD COLUMN source TEXT",
    "ALTER TABLE samples ADD COLUMN observed_at DOUBLE PRECISION",
    "ALTER TABLE samples ADD COLUMN received_at BIGINT",
    "ALTER TABLE samples ADD COLUMN collector TEXT",
    "CREATE TABLE recovery_state (sensor TEXT PRIMARY KEY, state TEXT NOT NULL)",
    "CREATE TABLE forgotten_sensors (sensor TEXT PRIMARY KEY, cutoff DOUBLE PRECISION NOT NULL)",
    "CREATE TABLE ingestion_receipts (
        collector TEXT NOT NULL, id TEXT NOT NULL, digest TEXT NOT NULL,
        received_at BIGINT NOT NULL, added BIGINT NOT NULL, PRIMARY KEY (collector, id)
    )",
    "CREATE INDEX ingestion_receipts_received_at ON ingestion_receipts (received_at)",
];

/// Every change of the tables since the first version, in order. A server that
/// is one version behind still works with the newer tables: it names the
/// columns it writes.
pub(super) const MIGRATIONS: &[(i32, &[&str])] = &[
    (1, V1),
    (2, &["ALTER TABLE samples ADD COLUMN co2 INTEGER"]),
];

pub(super) const SAMPLE_INSERT: &str =
    "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi, co2, source,
                          observed_at, received_at, collector) ";

pub(super) const KEEP_EXISTING: &str = " ON CONFLICT (sensor, ts) DO NOTHING";

pub(super) const PREFER_NEW_LIVE: &str = " ON CONFLICT (sensor, ts) DO UPDATE SET
    temperature = excluded.temperature, humidity = excluded.humidity,
    battery = excluded.battery, rssi = excluded.rssi, co2 = excluded.co2, source = excluded.source,
    observed_at = excluded.observed_at, received_at = excluded.received_at,
    collector = excluded.collector
    WHERE samples.source IS NULL OR samples.source = 'device_history'
       OR excluded.observed_at > samples.observed_at";

#[cfg(feature = "duckdb")]
pub(super) const STATE_WRITE: &str = " ON CONFLICT (sensor) DO UPDATE SET state = excluded.state";

#[derive(Clone)]
pub(crate) struct Observation {
    pub sample: Sample,
    pub observed_at: f64,
}

#[derive(Clone)]
pub(crate) struct Receipt {
    pub collector: String,
    pub id: String,
    pub digest: String,
    pub prune_before: i64,
}

pub(crate) struct Write {
    pub observations: Vec<Observation>,
    pub history: bool,
    pub received_at: i64,
    pub receipt: Option<Receipt>,
    pub state: Option<(String, String)>,
    pub checkpoint: Option<(String, i64)>,
}

impl Write {
    pub fn source(&self) -> &'static str {
        if self.history {
            "device_history"
        } else {
            "live"
        }
    }

    pub fn collector(&self) -> Option<&str> {
        self.receipt.as_ref().map(|r| r.collector.as_str())
    }

    pub(super) fn upsert(&self) -> &'static str {
        if self.history {
            KEEP_EXISTING
        } else {
            PREFER_NEW_LIVE
        }
    }
}

macro_rules! dispatch_store {
    ($self:expr, $method:ident($($arg:expr),*)) => {
        match $self {
            super::Store::Sqlite(s) => s.$method($($arg),*).await,
            #[cfg(feature = "postgres")]
            super::Store::Postgres(s) => s.$method($($arg),*).await,
            #[cfg(feature = "duckdb")]
            super::Store::DuckDb(s) => s.$method($($arg),*).await,
        }
    };
}

impl super::Store {
    pub(crate) async fn commit_ingestion(&self, write: Write) -> anyhow::Result<u64> {
        dispatch_store!(self, commit_ingestion(write))
    }

    pub(crate) async fn receipt(
        &self,
        collector: &str,
        id: &str,
    ) -> anyhow::Result<Option<(String, i64)>> {
        dispatch_store!(self, receipt(collector, id))
    }

    pub(crate) async fn recovery_states(&self) -> anyhow::Result<Vec<(String, String)>> {
        dispatch_store!(self, recovery_states())
    }

    pub(crate) async fn recovery_state(&self, sensor: &str) -> anyhow::Result<Option<String>> {
        dispatch_store!(self, recovery_state(sensor))
    }

    pub(crate) async fn forgotten_at(&self, sensor: &str) -> anyhow::Result<Option<f64>> {
        dispatch_store!(self, forgotten_at(sensor))
    }

    pub(crate) async fn forget_at(&self, sensor: &str, cutoff: f64) -> anyhow::Result<()> {
        dispatch_store!(self, forget_at(sensor, cutoff))
    }
}
