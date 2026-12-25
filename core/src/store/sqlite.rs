use std::str::FromStr;

use anyhow::Result;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use sqlx::{QueryBuilder, Row, Sqlite as Database};

use super::ingestion::{self, Write};
use super::{AC_INSERT_Q, SCHEMA, SQLITE_LATEST_SQL, Sensor, StoredLatest, history_sql};
use crate::model::{AcSample, Bucket, Sample};

pub struct Sqlite {
    pool: SqlitePool,
}

impl Sqlite {
    pub async fn open(url: &str) -> Result<Self> {
        let options = SqliteConnectOptions::from_str(url)?
            .create_if_missing(true)
            // Readers do not block the writer.
            .journal_mode(SqliteJournalMode::Wal);
        // One connection: an in-memory database exists once per connection,
        // and one writer is all SQLite allows anyway.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        let mut tx = pool.begin().await?;
        for statement in SCHEMA {
            sqlx::query(*statement).execute(&mut *tx).await?;
        }
        sqlx::query(ingestion::VERSION_TABLE)
            .execute(&mut *tx)
            .await?;
        let version: i32 =
            sqlx::query_scalar("SELECT coalesce(max(version), 0) FROM thermopro_schema")
                .fetch_one(&mut *tx)
                .await?;
        for (next, statements) in ingestion::MIGRATIONS.iter().filter(|(v, _)| *v > version) {
            for statement in *statements {
                sqlx::query(*statement).execute(&mut *tx).await?;
            }
            sqlx::query("INSERT INTO thermopro_schema VALUES (?)")
                .bind(next)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(Self { pool })
    }

    pub async fn put_sensors(&self, sensors: &[Sensor]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for s in sensors {
            sqlx::query("INSERT INTO sensors (id, name) VALUES (?, ?) ON CONFLICT (id) DO UPDATE SET name = excluded.name")
                .bind(&s.id)
                .bind(&s.name)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn sensors(&self) -> Result<Vec<Sensor>> {
        let rows = sqlx::query("SELECT id, name FROM sensors ORDER BY id")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .iter()
            .map(|r| Sensor {
                id: r.get(0),
                name: r.get(1),
            })
            .collect())
    }

    pub async fn forget(&self, sensor: &str) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for sql in [
            "DELETE FROM samples WHERE sensor = ?",
            "DELETE FROM sensors WHERE id = ?",
        ] {
            sqlx::query(sql).bind(sensor).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn put_samples(&self, samples: &[Sample]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for s in samples {
            sqlx::query(
                "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi, co2) VALUES (?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (sensor, ts) DO UPDATE SET temperature = excluded.temperature, \
                 humidity = excluded.humidity, battery = excluded.battery, rssi = excluded.rssi, co2 = excluded.co2",
            )
            .bind(&s.sensor)
            .bind(s.ts)
            .bind(s.temperature)
            .bind(s.humidity)
            .bind(s.battery.map(i16::from))
            .bind(s.rssi)
            .bind(s.co2.map(i32::from))
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn add_samples(&self, samples: &[Sample]) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let mut added = 0;
        for s in samples {
            added += sqlx::query(
                "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi, co2) VALUES (?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (sensor, ts) DO NOTHING",
            )
            .bind(&s.sensor)
            .bind(s.ts)
            .bind(s.temperature)
            .bind(s.humidity)
            .bind(s.battery.map(i16::from))
            .bind(s.rssi)
            .bind(s.co2.map(i32::from))
            .execute(&mut *tx)
            .await?
            .rows_affected();
        }
        tx.commit().await?;
        Ok(added)
    }

    pub async fn samples(&self, sensor: &str, from: i64, limit: i64) -> Result<Vec<Sample>> {
        let rows = sqlx::query(
            "SELECT sensor, ts, temperature, humidity, battery, rssi, co2 FROM samples \
             WHERE sensor = ? AND ts >= ? ORDER BY ts LIMIT ?",
        )
        .bind(sensor)
        .bind(from)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Sample {
                sensor: r.get(0),
                ts: r.get(1),
                temperature: r.get(2),
                humidity: r.get(3),
                battery: r.get::<Option<i16>, _>(4).map(|b| b as u8),
                rssi: r.get(5),
                co2: r.get::<Option<i32>, _>(6).map(|c| c as u16),
            })
            .collect())
    }

    pub async fn times(&self, sensor: &str, from: i64) -> Result<Vec<i64>> {
        Ok(
            sqlx::query("SELECT ts FROM samples WHERE sensor = ? AND ts >= ? ORDER BY ts")
                .bind(sensor)
                .bind(from)
                .fetch_all(&self.pool)
                .await?
                .iter()
                .map(|r| r.get(0))
                .collect(),
        )
    }

    pub async fn memory_read(&self, sensor: &str) -> Result<Option<i64>> {
        let row = sqlx::query("SELECT ts FROM memory_reads WHERE sensor = ?")
            .bind(sensor)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| r.get(0)))
    }

    pub async fn set_memory_read(&self, sensor: &str, ts: i64) -> Result<()> {
        sqlx::query(
            "INSERT INTO memory_reads (sensor, ts) VALUES (?, ?) \
             ON CONFLICT (sensor) DO UPDATE SET ts = excluded.ts",
        )
        .bind(sensor)
        .bind(ts)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn put_ac_samples(&self, samples: &[AcSample]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for s in samples {
            sqlx::query(AC_INSERT_Q)
                .bind(&s.unit)
                .bind(s.ts)
                .bind(s.on)
                .bind(&s.mode)
                .bind(s.target)
                .bind(s.indoor)
                .bind(s.outdoor)
                .bind(s.energy_wh)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    #[cfg(test)]
    pub async fn count_ac(&self) -> i64 {
        sqlx::query("SELECT count(*) FROM ac_samples")
            .fetch_one(&self.pool)
            .await
            .unwrap()
            .get(0)
    }

    pub async fn latest(&self) -> Result<Vec<StoredLatest>> {
        let rows = sqlx::query(SQLITE_LATEST_SQL).fetch_all(&self.pool).await?;
        Ok(rows
            .iter()
            .map(|r| StoredLatest {
                sample: Sample {
                    sensor: r.get(0),
                    ts: r.get(1),
                    temperature: r.get(2),
                    humidity: r.get(3),
                    battery: r.get::<Option<i16>, _>(4).map(|b| b as u8),
                    rssi: r.get(5),
                    co2: r.get::<Option<i32>, _>(6).map(|c| c as u16),
                },
                seen: r.get::<Option<f64>, _>(7).unwrap_or(0.0),
            })
            .collect())
    }

    pub async fn first_ts(&self, sensor: &str) -> Result<Option<i64>> {
        let row = sqlx::query("SELECT min(ts) FROM samples WHERE sensor = ?")
            .bind(sensor)
            .fetch_one(&self.pool)
            .await?;
        Ok(row.get(0))
    }

    pub async fn history(
        &self,
        sensor: &str,
        from: i64,
        to: i64,
        step: i64,
    ) -> Result<Vec<Bucket>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(history_sql(false)))
            .bind(step)
            .bind(sensor)
            .bind(from)
            .bind(to)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .iter()
            .map(|r| Bucket {
                ts: r.get(0),
                temperature: r.get(1),
                temperature_min: r.get(2),
                temperature_max: r.get(3),
                humidity: r.get(4),
                co2: r.get(5),
            })
            .collect())
    }
}

impl Sqlite {
    pub(super) async fn commit_ingestion(&self, write: Write) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let mut added = 0;
        for chunk in write.observations.chunks(64) {
            let mut query = QueryBuilder::<Database>::new(ingestion::SAMPLE_INSERT);
            query.push_values(chunk, |mut bind, row| {
                let s = &row.sample;
                bind.push_bind(&s.sensor)
                    .push_bind(s.ts)
                    .push_bind(s.temperature)
                    .push_bind(s.humidity)
                    .push_bind(s.battery.map(i16::from))
                    .push_bind(s.rssi)
                    .push_bind(s.co2.map(i32::from))
                    .push_bind(write.source())
                    .push_bind(row.observed_at)
                    .push_bind(write.received_at)
                    .push_bind(write.collector());
            });
            query.push(write.upsert());
            added += query.build().execute(&mut *tx).await?.rows_affected();
        }
        if let Some((sensor, state)) = &write.state {
            sqlx::query(
                "INSERT INTO recovery_state (sensor, state) VALUES (?, ?)
                ON CONFLICT (sensor) DO UPDATE SET state = excluded.state",
            )
            .bind(sensor)
            .bind(state)
            .execute(&mut *tx)
            .await?;
        }
        if let Some((sensor, ts)) = &write.checkpoint {
            sqlx::query("INSERT INTO memory_reads (sensor, ts) VALUES (?, ?) ON CONFLICT (sensor) DO UPDATE SET ts = excluded.ts WHERE memory_reads.ts < excluded.ts")
                .bind(sensor).bind(ts).execute(&mut *tx).await?;
        }
        if let Some(r) = &write.receipt {
            sqlx::query("INSERT INTO ingestion_receipts (collector, id, digest, received_at, added) VALUES (?, ?, ?, ?, ?)")
                .bind(&r.collector).bind(&r.id).bind(&r.digest)
                .bind(write.received_at).bind(if write.history { added as i64 } else { 0 }).execute(&mut *tx).await?;
            sqlx::query("DELETE FROM ingestion_receipts WHERE received_at < ?")
                .bind(r.prune_before)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(added)
    }

    pub async fn receipt(&self, collector: &str, id: &str) -> Result<Option<(String, i64)>> {
        Ok(sqlx::query_as(
            "SELECT digest, added FROM ingestion_receipts WHERE collector = ? AND id = ?",
        )
        .bind(collector)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    pub async fn recovery_states(&self) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query_as("SELECT sensor, state FROM recovery_state")
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn recovery_state(&self, sensor: &str) -> Result<Option<String>> {
        Ok(
            sqlx::query_scalar("SELECT state FROM recovery_state WHERE sensor = ?")
                .bind(sensor)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn forgotten_at(&self, sensor: &str) -> Result<Option<f64>> {
        Ok(
            sqlx::query_scalar("SELECT cutoff FROM forgotten_sensors WHERE sensor = ?")
                .bind(sensor)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn forget_at(&self, sensor: &str, cutoff: f64) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for sql in [
            "DELETE FROM samples WHERE sensor = ?",
            "DELETE FROM sensors WHERE id = ?",
            "DELETE FROM recovery_state WHERE sensor = ?",
        ] {
            sqlx::query(sql).bind(sensor).execute(&mut *tx).await?;
        }
        sqlx::query("INSERT INTO forgotten_sensors (sensor, cutoff) VALUES (?, ?) ON CONFLICT (sensor) DO UPDATE SET cutoff = excluded.cutoff").bind(sensor).bind(cutoff).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO memory_reads (sensor, ts) VALUES (?, ?) ON CONFLICT (sensor) DO UPDATE SET ts = excluded.ts WHERE memory_reads.ts < excluded.ts")
            .bind(sensor).bind(cutoff as i64).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Store, tests::exercise};

    #[tokio::test]
    async fn in_memory() {
        exercise(&Store::open("sqlite::memory:").await.unwrap()).await;
    }

    #[tokio::test]
    async fn latest_reads_samples_without_sensor_metadata_and_preserves_when_they_were_seen() {
        let sqlite = super::Sqlite::open("sqlite::memory:").await.unwrap();
        assert!(sqlite.latest().await.unwrap().is_empty());
        sqlx::query(
            "INSERT INTO samples (sensor, ts, temperature, humidity, source, observed_at) VALUES
             ('live', 60, 12, 48, 'live', 61.5),
             ('live', 120, 13, 49, 'live', 121.5),
             ('archive', 120, 7, 73, 'device_history', NULL),
             ('with-history', 60, 17, 53, 'live', 61.25),
             ('with-history', 120, 18, 54, 'device_history', NULL),
             ('legacy', 120, 22, 38, NULL, NULL)",
        )
        .execute(&sqlite.pool)
        .await
        .unwrap();

        let latest = sqlite.latest().await.unwrap();
        let readings: Vec<_> = latest
            .iter()
            .map(|latest| (latest.sample.sensor.as_str(), latest.sample.ts, latest.seen))
            .collect();
        assert_eq!(
            readings,
            [
                ("archive", 120, 0.0),
                ("legacy", 120, 120.0),
                ("live", 120, 121.5),
                ("with-history", 120, 61.25),
            ]
        );
    }

    #[tokio::test]
    async fn migrates_a_legacy_file_and_reopens() {
        use super::super::tests::{LEGACY_ROWS, check_legacy};
        use super::{SCHEMA, SqliteConnectOptions, SqlitePoolOptions};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let pool = SqlitePoolOptions::new()
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(&path)
                    .create_if_missing(true),
            )
            .await
            .unwrap();
        for statement in SCHEMA.iter().chain(LEGACY_ROWS) {
            sqlx::query(*statement).execute(&pool).await.unwrap();
        }
        pool.close().await;
        let url = format!("sqlite://{}", path.display());
        for _ in 0..2 {
            check_legacy(&Store::open(&url).await.unwrap()).await;
        }
    }

    #[tokio::test]
    async fn adds_co2_to_a_database_of_the_version_before() {
        use super::super::tests::{LEGACY_ROWS, check_legacy};
        use super::{SCHEMA, SqliteConnectOptions, SqlitePoolOptions, ingestion};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .connect_with(options)
            .await
            .unwrap();
        let version = "INSERT INTO thermopro_schema VALUES (1)";
        for statement in SCHEMA
            .iter()
            .chain(LEGACY_ROWS)
            .chain(&[ingestion::VERSION_TABLE, version])
            .chain(ingestion::MIGRATIONS[0].1)
        {
            sqlx::query(*statement).execute(&pool).await.unwrap();
        }
        let url = format!("sqlite://{}", path.display());
        for _ in 0..2 {
            check_legacy(&Store::open(&url).await.unwrap()).await;
        }
        // The version before writes to the new table as it did.
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi, source, \
             observed_at, received_at, collector) VALUES ('AC12', 120, 13, 60, 100, -70, 'live', \
             121, 121, NULL){}",
            ingestion::PREFER_NEW_LIVE.replace("co2 = excluded.co2,", "")
        )))
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;
    }
}
