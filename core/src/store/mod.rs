//! Where the history lives: SQLite, PostgreSQL or DuckDB, chosen by URL.
//!
//! The schema is the same in all three:
//!
//! ```sql
//! sensors (id TEXT PRIMARY KEY, name TEXT NOT NULL)
//! samples (sensor TEXT, ts BIGINT, temperature DOUBLE PRECISION,
//!          humidity DOUBLE PRECISION, battery SMALLINT, rssi SMALLINT,
//!          co2 INTEGER, PRIMARY KEY (sensor, ts))
//! memory_reads (sensor TEXT PRIMARY KEY, ts BIGINT)
//! ```
//!
//! One row per sensor and sample interval, kept forever. At one row a
//! minute that is about 525,000 rows a year per sensor.

use anyhow::{Result, bail};

use crate::model::{AcSample, Bucket, Sample};

#[cfg(feature = "duckdb")]
mod duck;
pub(crate) mod ingestion;
#[cfg(feature = "postgres")]
mod postgres;
mod sqlite;

pub(crate) const SCHEMA: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS sensors (id TEXT PRIMARY KEY, name TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS samples (
        sensor TEXT NOT NULL,
        ts BIGINT NOT NULL,
        temperature DOUBLE PRECISION NOT NULL,
        humidity DOUBLE PRECISION NOT NULL,
        battery SMALLINT,
        rssi SMALLINT,
        PRIMARY KEY (sensor, ts)
    )",
    "CREATE TABLE IF NOT EXISTS memory_reads (sensor TEXT PRIMARY KEY, ts BIGINT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS ac_samples (
        unit TEXT NOT NULL,
        ts BIGINT NOT NULL,
        power_on BOOLEAN,
        mode TEXT,
        target DOUBLE PRECISION,
        indoor DOUBLE PRECISION,
        outdoor DOUBLE PRECISION,
        energy_wh DOUBLE PRECISION,
        PRIMARY KEY (unit, ts)
    )",
];

pub(crate) const AC_INSERT_Q: &str = "INSERT INTO ac_samples (unit, ts, power_on, mode, target, indoor, outdoor, energy_wh) \
     VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (unit, ts) DO UPDATE SET power_on = excluded.power_on, mode = excluded.mode, \
     target = excluded.target, indoor = excluded.indoor, outdoor = excluded.outdoor, energy_wh = excluded.energy_wh";
#[cfg(feature = "postgres")]
pub(crate) const AC_INSERT_PG: &str = "INSERT INTO ac_samples (unit, ts, power_on, mode, target, indoor, outdoor, energy_wh) \
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (unit, ts) DO UPDATE SET power_on = excluded.power_on, mode = excluded.mode, \
     target = excluded.target, indoor = excluded.indoor, outdoor = excluded.outdoor, energy_wh = excluded.energy_wh";

/// A sensor with its name, as the store knows it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Sensor {
    pub id: String,
    pub name: String,
}

/// Latest value with a known advertisement time, or zero for recovered-only history.
pub struct StoredLatest {
    pub sample: Sample,
    pub seen: f64,
}

pub enum Store {
    Sqlite(sqlite::Sqlite),
    #[cfg(feature = "postgres")]
    Postgres(postgres::Postgres),
    #[cfg(feature = "duckdb")]
    DuckDb(duck::Duck),
}

impl Store {
    /// Opens the store and creates the tables when they are missing.
    ///
    /// `sqlite://path`, `sqlite::memory:`, `postgres://...` or
    /// `postgresql://...`, and `duckdb://path` (when built with the
    /// `duckdb` feature).
    pub async fn open(url: &str) -> Result<Self> {
        if url.starts_with("sqlite:") {
            Ok(Store::Sqlite(sqlite::Sqlite::open(url).await?))
        } else if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            #[cfg(feature = "postgres")]
            {
                Ok(Store::Postgres(postgres::Postgres::open(url).await?))
            }
            #[cfg(not(feature = "postgres"))]
            {
                bail!("this build has no PostgreSQL support")
            }
        } else if let Some(path) = url.strip_prefix("duckdb://") {
            #[cfg(feature = "duckdb")]
            {
                Ok(Store::DuckDb(duck::Duck::open(path)?))
            }
            #[cfg(not(feature = "duckdb"))]
            {
                let _ = path;
                bail!("this build has no DuckDB support; build with --features duckdb")
            }
        } else {
            bail!("unknown database URL; use sqlite://, postgres:// or duckdb://")
        }
    }

    pub async fn put_sensors(&self, sensors: &[Sensor]) -> Result<()> {
        match self {
            Store::Sqlite(s) => s.put_sensors(sensors).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.put_sensors(sensors).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.put_sensors(sensors).await,
        }
    }

    pub async fn sensors(&self) -> Result<Vec<Sensor>> {
        match self {
            Store::Sqlite(s) => s.sensors().await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.sensors().await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.sensors().await,
        }
    }

    /// Deletes a sensor with all its samples.
    pub async fn forget(&self, sensor: &str) -> Result<()> {
        match self {
            Store::Sqlite(s) => s.forget(sensor).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.forget(sensor).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.forget(sensor).await,
        }
    }

    /// Writes samples; a second sample for the same sensor and time
    /// replaces the first.
    pub async fn put_samples(&self, samples: &[Sample]) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        match self {
            Store::Sqlite(s) => s.put_samples(samples).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.put_samples(samples).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.put_samples(samples).await,
        }
    }

    /// Returns the number of samples inserted without replacing stored rows.
    pub async fn add_samples(&self, samples: &[Sample]) -> Result<u64> {
        if samples.is_empty() {
            return Ok(0);
        }
        match self {
            Store::Sqlite(s) => s.add_samples(samples).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.add_samples(samples).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.add_samples(samples).await,
        }
    }

    /// At most `limit` samples of a sensor since `from`, oldest first.
    pub async fn samples(&self, sensor: &str, from: i64, limit: i64) -> Result<Vec<Sample>> {
        match self {
            Store::Sqlite(s) => s.samples(sensor, from, limit).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.samples(sensor, from, limit).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.samples(sensor, from, limit).await,
        }
    }

    /// The times of a sensor's samples since `from`, oldest first.
    pub async fn times(&self, sensor: &str, from: i64) -> Result<Vec<i64>> {
        match self {
            Store::Sqlite(s) => s.times(sensor, from).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.times(sensor, from).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.times(sensor, from).await,
        }
    }

    /// Up to when the sensor's own memory was read. Holes before that stay:
    /// the thermometer had nothing for them.
    pub async fn memory_read(&self, sensor: &str) -> Result<Option<i64>> {
        match self {
            Store::Sqlite(s) => s.memory_read(sensor).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.memory_read(sensor).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.memory_read(sensor).await,
        }
    }

    /// Remembers that the memory was read up to `ts`.
    pub async fn set_memory_read(&self, sensor: &str, ts: i64) -> Result<()> {
        match self {
            Store::Sqlite(s) => s.set_memory_read(sensor, ts).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.set_memory_read(sensor, ts).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.set_memory_read(sensor, ts).await,
        }
    }

    /// Writes air conditioner samples; same unit and time replaces.
    pub async fn put_ac_samples(&self, samples: &[AcSample]) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        match self {
            Store::Sqlite(s) => s.put_ac_samples(samples).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.put_ac_samples(samples).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.put_ac_samples(samples).await,
        }
    }

    /// The number of stored air conditioner samples, for the tests.
    #[cfg(test)]
    pub async fn count_ac(&self) -> i64 {
        match self {
            Store::Sqlite(s) => s.count_ac().await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.count_ac().await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.count_ac().await,
        }
    }

    /// The newest sample of each sensor.
    pub async fn latest(&self) -> Result<Vec<StoredLatest>> {
        match self {
            Store::Sqlite(s) => s.latest().await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.latest().await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.latest().await,
        }
    }

    /// Buckets of `step` seconds for one sensor, from `from` (inclusive) to
    /// `to` (exclusive), oldest first. Empty buckets are left out.
    pub async fn history(
        &self,
        sensor: &str,
        from: i64,
        to: i64,
        step: i64,
    ) -> Result<Vec<Bucket>> {
        if step <= 0 {
            bail!("step must be positive");
        }
        match self {
            Store::Sqlite(s) => s.history(sensor, from, to, step).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.history(sensor, from, to, step).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.history(sensor, from, to, step).await,
        }
    }

    /// The time of a sensor's oldest sample, if it has any.
    pub async fn first_ts(&self, sensor: &str) -> Result<Option<i64>> {
        match self {
            Store::Sqlite(s) => s.first_ts(sensor).await,
            #[cfg(feature = "postgres")]
            Store::Postgres(s) => s.first_ts(sensor).await,
            #[cfg(feature = "duckdb")]
            Store::DuckDb(s) => s.first_ts(sensor).await,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Store::Sqlite(_) => "sqlite",
            #[cfg(feature = "postgres")]
            Store::Postgres(_) => "postgres",
            #[cfg(feature = "duckdb")]
            Store::DuckDb(_) => "duckdb",
        }
    }
}

/// The SQL of the history query, with the placeholder style of the backend:
/// `?` for SQLite and DuckDB, `$n` for PostgreSQL. The bucket is
/// `ts - ts % step`, which every backend computes on integers.
pub(crate) fn history_sql(dollar: bool) -> String {
    let p = |n: usize| {
        if dollar {
            format!("${n}")
        } else {
            "?".to_string()
        }
    };
    // Parameters in order: step, sensor, from, to. The bucket is computed
    // once in the subquery, so GROUP BY names a plain column everywhere.
    format!(
        "SELECT bucket, avg(temperature), min(temperature), max(temperature), avg(humidity), \
                avg(CAST(co2 AS DOUBLE PRECISION)) \
         FROM (SELECT ts - ts % {step} AS bucket, temperature, humidity, co2 FROM samples \
               WHERE sensor = {sensor} AND ts >= {from} AND ts < {to}) b \
         GROUP BY bucket ORDER BY bucket",
        step = p(1),
        sensor = p(2),
        from = p(3),
        to = p(4),
    )
}

macro_rules! select_latest {
    ($prefix:literal, $source:literal) => {
        concat!(
            $prefix,
            "SELECT s.sensor, s.ts, s.temperature, s.humidity, s.battery, s.rssi, s.co2,
             CASE WHEN s.source = 'live' THEN s.observed_at
                  WHEN s.source = 'device_history' THEN
                      (SELECT COALESCE(p.observed_at, CAST(p.ts AS DOUBLE PRECISION)) FROM samples p
                       WHERE p.sensor = s.sensor AND (p.source = 'live' OR p.source IS NULL)
                       ORDER BY p.ts DESC LIMIT 1)
                  ELSE CAST(s.ts AS DOUBLE PRECISION) END ",
            $source,
            " ORDER BY s.sensor",
        )
    };
}

#[cfg(any(feature = "postgres", feature = "duckdb"))]
pub(crate) const LATEST_SQL: &str = select_latest!(
    "",
    "FROM samples s JOIN (SELECT sensor, max(ts) AS ts FROM samples GROUP BY sensor) l
     ON s.sensor = l.sensor AND s.ts = l.ts"
);

// Walk the (sensor, ts) index by sensor, then seek to each sensor's last timestamp.
// Archived samples can exist without a corresponding row in the sensors table.
const SQLITE_LATEST_SQL: &str = select_latest!(
    "WITH RECURSIVE sensor_ids(sensor) AS (
         SELECT min(sensor) FROM samples
         UNION ALL
         SELECT (SELECT min(next.sensor) FROM samples next WHERE next.sensor > sensor_ids.sensor)
         FROM sensor_ids WHERE sensor_ids.sensor IS NOT NULL
     ) ",
    "FROM sensor_ids JOIN samples s ON s.sensor = sensor_ids.sensor
         AND s.ts = (SELECT max(newest.ts) FROM samples newest WHERE newest.sensor = sensor_ids.sensor)
     WHERE sensor_ids.sensor IS NOT NULL"
);

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn sample(sensor: &str, ts: i64, t: f64) -> Sample {
        Sample {
            sensor: sensor.into(),
            ts,
            temperature: t,
            humidity: 50.0,
            co2: None,
            battery: Some(100),
            rssi: Some(-70),
        }
    }

    /// The same checks for every backend.
    pub async fn exercise(store: &Store) {
        store
            .put_sensors(&[
                Sensor {
                    id: "A1B2".into(),
                    name: "Balcony".into(),
                },
                Sensor {
                    id: "C3D4".into(),
                    name: "Office".into(),
                },
            ])
            .await
            .unwrap();
        // A rename replaces the name.
        store
            .put_sensors(&[Sensor {
                id: "A1B2".into(),
                name: "Balcony (living room)".into(),
            }])
            .await
            .unwrap();
        let sensors = store.sensors().await.unwrap();
        assert_eq!(sensors.len(), 2);
        assert!(sensors.contains(&Sensor {
            id: "A1B2".into(),
            name: "Balcony (living room)".into()
        }));

        store
            .put_samples(&[
                sample("A1B2", 0, 1.0),
                sample("A1B2", 60, 3.0),
                sample("A1B2", 120, 5.0),
                sample("A1B2", 300, -2.5),
                sample("C3D4", 60, 21.0),
            ])
            .await
            .unwrap();
        // Same sensor and time: replaced, not added.
        store
            .put_samples(&[sample("A1B2", 120, 8.0)])
            .await
            .unwrap();

        let latest = store
            .latest()
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.sample)
            .collect::<Vec<_>>();
        assert_eq!(
            latest,
            vec![sample("A1B2", 300, -2.5), sample("C3D4", 60, 21.0)]
        );

        let h = store.history("A1B2", 0, 600, 300).await.unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].ts, 0);
        assert_eq!(h[0].temperature, 4.0); // (1 + 3 + 8) / 3
        assert_eq!(h[0].temperature_min, 1.0);
        assert_eq!(h[0].temperature_max, 8.0);
        assert_eq!(h[0].humidity, 50.0);
        assert_eq!(h[1].ts, 300);
        assert_eq!(h[1].temperature, -2.5);

        // The range is [from, to).
        assert_eq!(store.history("A1B2", 60, 300, 60).await.unwrap().len(), 2);
        assert!(store.history("none", 0, 600, 60).await.unwrap().is_empty());
        assert!(store.history("A1B2", 0, 600, 0).await.is_err());
        assert_eq!(store.first_ts("A1B2").await.unwrap(), Some(0));
        assert_eq!(store.first_ts("C3D4").await.unwrap(), Some(60));
        assert_eq!(store.first_ts("none").await.unwrap(), None);

        // From a thermometer's memory: only where there is no row yet.
        let kept = |ts, t| Sample {
            battery: None,
            rssi: None,
            ..sample("C3D4", ts, t)
        };
        for expected in [2, 0] {
            let added = store
                .add_samples(&[kept(120, 20.0), kept(60, 99.0), kept(0, 19.0)])
                .await
                .unwrap();
            assert_eq!(added, expected);
        }
        assert_eq!(store.times("C3D4", 0).await.unwrap(), [0, 60, 120]);
        assert_eq!(store.times("C3D4", 60).await.unwrap(), [60, 120]);
        let h = store.history("C3D4", 0, 180, 60).await.unwrap();
        assert_eq!(
            h.iter().map(|b| b.temperature).collect::<Vec<_>>(),
            [19.0, 21.0, 20.0]
        );
        assert_eq!(
            store.samples("C3D4", 0, 2).await.unwrap(),
            [kept(0, 19.0), sample("C3D4", 60, 21.0)]
        );
        assert_eq!(
            store.samples("C3D4", 61, 2).await.unwrap(),
            [kept(120, 20.0)]
        );
        assert_eq!(store.memory_read("C3D4").await.unwrap(), None);
        store.set_memory_read("C3D4", 60).await.unwrap();
        store.set_memory_read("C3D4", 120).await.unwrap();
        assert_eq!(store.memory_read("C3D4").await.unwrap(), Some(120));

        // An air monitor also has carbon dioxide; a gap in it stays out of the
        // average.
        let air = |ts, co2| Sample {
            co2,
            ..sample("9012", ts, 21.0)
        };
        let rows = [air(0, Some(600)), air(60, None), air(120, Some(901))];
        store.put_samples(&rows[..2]).await.unwrap();
        store.add_samples(&rows[2..]).await.unwrap();
        assert_eq!(store.samples("9012", 0, 9).await.unwrap(), rows);
        store.put_samples(&[air(120, Some(41_000))]).await.unwrap();
        let latest = store.latest().await.unwrap();
        let latest = latest.iter().find(|r| r.sample.sensor == "9012").unwrap();
        assert_eq!((latest.sample.co2, latest.seen), (Some(41_000), 120.0));
        let co2 = async |step| -> Vec<_> {
            let h = store.history("9012", 0, 300, step).await.unwrap();
            h.iter().map(|b| b.co2).collect()
        };
        assert_eq!(co2(60).await, [Some(600.0), None, Some(41_000.0)]);
        assert_eq!(co2(300).await, [Some(20_800.0)]);
        store.forget("9012").await.unwrap();

        store.forget("C3D4").await.unwrap();
        assert_eq!(store.first_ts("C3D4").await.unwrap(), None);
        assert_eq!(store.sensors().await.unwrap().len(), 1);
        assert_eq!(store.first_ts("A1B2").await.unwrap(), Some(0));

        let ac = |ts, target| AcSample {
            unit: "Bedroom".into(),
            ts,
            on: Some(true),
            mode: Some("HEAT".into()),
            target: Some(target),
            indoor: Some(21.0),
            outdoor: None,
            energy_wh: Some(1000.0),
        };
        store
            .put_ac_samples(&[ac(0, 22.0), ac(60, 23.0)])
            .await
            .unwrap();
        store.put_ac_samples(&[ac(60, 24.0)]).await.unwrap();
        assert_eq!(store.count_ac().await, 2);
        exercise_ingestion(store).await;
    }

    pub const LEGACY_ROWS: &[&str] = &[
        "INSERT INTO sensors VALUES ('AC12', 'Cellar')",
        "INSERT INTO samples VALUES ('AC12', 60, 12.5, 65.0, 100, -73)",
        "INSERT INTO ac_samples VALUES ('Air', 60, true, 'HEAT', 22.0, 20.0, 5.0, 123)",
        "INSERT INTO memory_reads VALUES ('AC12', 61)",
    ];

    pub async fn check_legacy(store: &Store) {
        assert_eq!(store.sensors().await.unwrap()[0].name, "Cellar");
        assert_eq!(
            store.samples("AC12", 0, 1).await.unwrap()[0].temperature,
            12.5
        );
        assert_eq!(store.latest().await.unwrap()[0].seen, 60.0);
        let old = store.history("AC12", 0, 120, 60).await.unwrap();
        assert_eq!((old.len(), old[0].co2), (1, None));
        assert_eq!(store.count_ac().await, 1);
        assert_eq!(store.memory_read("AC12").await.unwrap(), Some(61));
        assert!(store.recovery_states().await.unwrap().is_empty());
    }

    pub async fn exercise_ingestion(store: &Store) {
        use super::ingestion::{Observation, Receipt, Write};

        let put = |sensor, bucket, seen, t, history, receipt: Option<Receipt>| Write {
            observations: vec![Observation {
                sample: Sample {
                    co2: Some(t as u16 * 10),
                    ..sample(sensor, bucket, t)
                },
                observed_at: seen,
            }],
            history,
            received_at: 300,
            receipt,
            state: history.then(|| (sensor.to_owned(), "test state".into())),
            checkpoint: history.then(|| (sensor.to_owned(), 300)),
        };
        let receipt = Receipt {
            collector: "test-collector".into(),
            id: "batch".into(),
            digest: "digest".into(),
            prune_before: 0,
        };
        let id = "11A1";
        store.forget_at(id, 1.0).await.unwrap();

        assert_eq!(
            store
                .commit_ingestion(put(id, 60, 60.0, 20.0, true, Some(receipt.clone())))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            store.receipt("test-collector", "batch").await.unwrap(),
            Some(("digest".into(), 1))
        );
        assert_eq!(store.forgotten_at(id).await.unwrap(), Some(1.0));
        assert_eq!(store.memory_read(id).await.unwrap(), Some(300));
        assert_eq!(
            store
                .latest()
                .await
                .unwrap()
                .into_iter()
                .find(|r| r.sample.sensor == id)
                .unwrap()
                .seen,
            0.0
        );

        let mut uncommitted = put(id, 120, 120.0, 27.0, true, Some(receipt));
        uncommitted.state = Some((id.into(), "uncommitted".into()));
        uncommitted.checkpoint = Some((id.into(), 500));
        assert!(store.commit_ingestion(uncommitted).await.is_err());
        assert_eq!(store.samples(id, 120, 1).await.unwrap().len(), 0);
        assert_eq!(
            store.recovery_states().await.unwrap(),
            [(id.into(), "test state".into())]
        );
        assert_eq!(store.memory_read(id).await.unwrap(), Some(300));

        store
            .commit_ingestion(put(id, 60, 75.0, 21.0, false, None))
            .await
            .unwrap();
        store
            .commit_ingestion(put(id, 60, 70.0, 40.0, false, None))
            .await
            .unwrap();
        store
            .commit_ingestion(put(id, 60, 60.0, 41.0, true, None))
            .await
            .unwrap();
        let latest = store
            .latest()
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.sample.sensor == id)
            .unwrap();
        assert_eq!(latest.sample.temperature, 21.0);
        assert_eq!(latest.sample.co2, Some(210));
        assert_eq!(latest.seen, 75.0);
    }
}
