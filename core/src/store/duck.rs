use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use duckdb::{Connection, OptionalExt, params};

use super::ingestion::{self, Write};

use super::{AC_INSERT_Q, LATEST_SQL, SCHEMA, Sensor, StoredLatest, history_sql};
use crate::model::{AcSample, Bucket, Sample};

/// DuckDB is synchronous and allows one writer per file: one connection,
/// used from the blocking thread pool.
pub struct Duck {
    conn: Arc<Mutex<Connection>>,
}

impl Duck {
    pub fn open(path: &str) -> Result<Self> {
        let mut conn = if path.is_empty() || path == ":memory:" {
            Connection::open_in_memory()?
        } else {
            Connection::open(path)?
        };
        let tx = conn.transaction()?;
        for statement in SCHEMA {
            tx.execute_batch(statement)?;
        }
        tx.execute_batch(ingestion::VERSION_TABLE)?;
        let version: i32 = tx.query_row(
            "SELECT coalesce(max(version), 0) FROM thermopro_schema",
            [],
            |row| row.get(0),
        )?;
        for (next, statements) in ingestion::MIGRATIONS.iter().filter(|(v, _)| *v > version) {
            for statement in *statements {
                tx.execute_batch(statement)?;
            }
            tx.execute("INSERT INTO thermopro_schema VALUES (?)", [next])?;
        }
        tx.commit()?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    async fn with<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| anyhow!("DuckDB connection poisoned"))?;
            f(&mut guard)
        })
        .await?
    }

    pub async fn put_sensors(&self, sensors: &[Sensor]) -> Result<()> {
        let sensors = sensors.to_vec();
        self.with(move |c| {
            let tx = c.transaction()?;
            for s in &sensors {
                tx.execute(
                    "INSERT INTO sensors (id, name) VALUES (?, ?) ON CONFLICT (id) DO UPDATE SET name = excluded.name",
                    params![s.id, s.name],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn sensors(&self) -> Result<Vec<Sensor>> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT id, name FROM sensors ORDER BY id")?;
            let rows = stmt.query_map([], |r| {
                Ok(Sensor {
                    id: r.get(0)?,
                    name: r.get(1)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
    }

    pub async fn forget(&self, sensor: &str) -> Result<()> {
        let sensor = sensor.to_string();
        self.with(move |c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM samples WHERE sensor = ?", params![sensor])?;
            tx.execute("DELETE FROM sensors WHERE id = ?", params![sensor])?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn put_samples(&self, samples: &[Sample]) -> Result<()> {
        let samples = samples.to_vec();
        self.with(move |c| {
            let tx = c.transaction()?;
            for s in &samples {
                tx.execute(
                    "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi, co2) VALUES (?, ?, ?, ?, ?, ?, ?) \
                     ON CONFLICT (sensor, ts) DO UPDATE SET temperature = excluded.temperature, \
                     humidity = excluded.humidity, battery = excluded.battery, rssi = excluded.rssi, co2 = excluded.co2",
                    params![s.sensor, s.ts, s.temperature, s.humidity, s.battery.map(i16::from), s.rssi, s.co2.map(i32::from)],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn add_samples(&self, samples: &[Sample]) -> Result<u64> {
        let samples = samples.to_vec();
        self.with(move |c| {
            let tx = c.transaction()?;
            let mut added = 0;
            for s in &samples {
                added += tx.execute(
                    "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi, co2) VALUES (?, ?, ?, ?, ?, ?, ?) \
                     ON CONFLICT (sensor, ts) DO NOTHING",
                    params![s.sensor, s.ts, s.temperature, s.humidity, s.battery.map(i16::from), s.rssi, s.co2.map(i32::from)],
                )?;
            }
            tx.commit()?;
            Ok(added as u64)
        })
        .await
    }

    pub async fn samples(&self, sensor: &str, from: i64, limit: i64) -> Result<Vec<Sample>> {
        let sensor = sensor.to_string();
        self.with(move |c| {
            let mut stmt = c.prepare(
                "SELECT sensor, ts, temperature, humidity, battery, rssi, co2 FROM samples \
                 WHERE sensor = ? AND ts >= ? ORDER BY ts LIMIT ?",
            )?;
            let rows = stmt.query_map(params![sensor, from, limit], |r| {
                Ok(Sample {
                    sensor: r.get(0)?,
                    ts: r.get(1)?,
                    temperature: r.get(2)?,
                    humidity: r.get(3)?,
                    battery: r.get::<_, Option<i16>>(4)?.map(|b| b as u8),
                    rssi: r.get(5)?,
                    co2: r.get::<_, Option<i32>>(6)?.map(|c| c as u16),
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
    }

    pub async fn times(&self, sensor: &str, from: i64) -> Result<Vec<i64>> {
        let sensor = sensor.to_string();
        self.with(move |c| {
            let mut stmt =
                c.prepare("SELECT ts FROM samples WHERE sensor = ? AND ts >= ? ORDER BY ts")?;
            let rows = stmt.query_map(params![sensor, from], |r| r.get(0))?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
    }

    pub async fn memory_read(&self, sensor: &str) -> Result<Option<i64>> {
        let sensor = sensor.to_string();
        self.with(move |c| {
            let mut stmt = c.prepare("SELECT ts FROM memory_reads WHERE sensor = ?")?;
            let mut rows = stmt.query_map(params![sensor], |r| r.get(0))?;
            Ok(rows.next().transpose()?)
        })
        .await
    }

    pub async fn set_memory_read(&self, sensor: &str, ts: i64) -> Result<()> {
        let sensor = sensor.to_string();
        self.with(move |c| {
            c.execute(
                "INSERT INTO memory_reads (sensor, ts) VALUES (?, ?) \
                 ON CONFLICT (sensor) DO UPDATE SET ts = excluded.ts",
                params![sensor, ts],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn put_ac_samples(&self, samples: &[AcSample]) -> Result<()> {
        let samples = samples.to_vec();
        self.with(move |c| {
            let tx = c.transaction()?;
            for s in &samples {
                tx.execute(
                    AC_INSERT_Q,
                    params![
                        s.unit,
                        s.ts,
                        s.on,
                        s.mode,
                        s.target,
                        s.indoor,
                        s.outdoor,
                        s.energy_wh
                    ],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    #[cfg(test)]
    pub async fn count_ac(&self) -> i64 {
        self.with(|c| Ok(c.query_row("SELECT count(*) FROM ac_samples", [], |r| r.get(0))?))
            .await
            .unwrap()
    }

    pub async fn latest(&self) -> Result<Vec<StoredLatest>> {
        self.with(|c| {
            let mut stmt = c.prepare(LATEST_SQL)?;
            let rows = stmt.query_map([], |r| {
                let sample = Sample {
                    sensor: r.get(0)?,
                    ts: r.get(1)?,
                    temperature: r.get(2)?,
                    humidity: r.get(3)?,
                    battery: r.get::<_, Option<i16>>(4)?.map(|b| b as u8),
                    rssi: r.get(5)?,
                    co2: r.get::<_, Option<i32>>(6)?.map(|c| c as u16),
                };
                Ok(StoredLatest {
                    seen: r.get::<_, Option<f64>>(7)?.unwrap_or(0.0),
                    sample,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
    }

    pub async fn first_ts(&self, sensor: &str) -> Result<Option<i64>> {
        let sensor = sensor.to_string();
        self.with(move |c| {
            Ok(c.query_row(
                "SELECT min(ts) FROM samples WHERE sensor = ?",
                params![sensor],
                |r| r.get(0),
            )?)
        })
        .await
    }

    pub async fn history(
        &self,
        sensor: &str,
        from: i64,
        to: i64,
        step: i64,
    ) -> Result<Vec<Bucket>> {
        let sensor = sensor.to_string();
        self.with(move |c| {
            let mut stmt = c.prepare(&history_sql(false))?;
            let rows = stmt.query_map(params![step, sensor, from, to], |r| {
                Ok(Bucket {
                    ts: r.get(0)?,
                    temperature: r.get(1)?,
                    temperature_min: r.get(2)?,
                    temperature_max: r.get(3)?,
                    humidity: r.get(4)?,
                    co2: r.get(5)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
    }
}

impl Duck {
    pub(super) async fn commit_ingestion(&self, write: Write) -> Result<u64> {
        self.with(move |c| {
            let tx = c.transaction()?;
            let mut added = 0;
            if !write.observations.is_empty() {
                let sql = format!("{} VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?){}",
                    ingestion::SAMPLE_INSERT, write.upsert());
                let mut statement = tx.prepare(&sql)?;
                for row in &write.observations {
                    let s = &row.sample;
                    added += statement.execute(params![
                        s.sensor, s.ts, s.temperature, s.humidity, s.battery.map(i16::from), s.rssi, s.co2.map(i32::from),
                        write.source(), row.observed_at, write.received_at, write.collector()
                    ])? as u64;
                }
            }
            if let Some((sensor, state)) = &write.state {
                tx.execute(
                    &format!("INSERT INTO recovery_state (sensor, state) VALUES (?, ?){}", ingestion::STATE_WRITE),
                    params![sensor, state],
                )?;
            }
            if let Some((sensor, ts)) = &write.checkpoint {
                tx.execute(CHECKPOINT, params![sensor, ts])?;
            }
            if let Some(r) = &write.receipt {
                tx.execute(
                    "INSERT INTO ingestion_receipts (collector, id, digest, received_at, added) VALUES (?, ?, ?, ?, ?)",
                    params![r.collector, r.id, r.digest, write.received_at, if write.history { added as i64 } else { 0 }],
                )?;
                tx.execute("DELETE FROM ingestion_receipts WHERE received_at < ?", [r.prune_before])?;
            }
            tx.commit()?;
            Ok(added)
        }).await
    }

    pub async fn receipt(&self, collector: &str, id: &str) -> Result<Option<(String, i64)>> {
        let (collector, id) = (collector.to_owned(), id.to_owned());
        self.with(move |c| {
            Ok(c.query_row(
                "SELECT digest, added FROM ingestion_receipts WHERE collector = ? AND id = ?",
                params![collector, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
        })
        .await
    }

    pub async fn recovery_states(&self) -> Result<Vec<(String, String)>> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT sensor, state FROM recovery_state")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
    }

    pub async fn recovery_state(&self, sensor: &str) -> Result<Option<String>> {
        let sensor = sensor.to_owned();
        self.with(move |c| {
            Ok(c.query_row(
                "SELECT state FROM recovery_state WHERE sensor = ?",
                [sensor],
                |r| r.get(0),
            )
            .optional()?)
        })
        .await
    }

    pub async fn forgotten_at(&self, sensor: &str) -> Result<Option<f64>> {
        let sensor = sensor.to_owned();
        self.with(move |c| {
            Ok(c.query_row(
                "SELECT cutoff FROM forgotten_sensors WHERE sensor = ?",
                [sensor],
                |r| r.get(0),
            )
            .optional()?)
        })
        .await
    }

    pub async fn forget_at(&self, sensor: &str, cutoff: f64) -> Result<()> {
        let sensor = sensor.to_owned();
        self.with(move |c| {
            let tx = c.transaction()?;
            for sql in [
                "DELETE FROM samples WHERE sensor = ?",
                "DELETE FROM sensors WHERE id = ?",
                "DELETE FROM recovery_state WHERE sensor = ?",
            ] {
                tx.execute(sql, [&sensor])?;
            }
            tx.execute(
                "INSERT INTO forgotten_sensors (sensor, cutoff) VALUES (?, ?) ON CONFLICT (sensor) DO UPDATE SET cutoff = excluded.cutoff",
                params![sensor, cutoff],
            )?;
            tx.execute(CHECKPOINT, params![sensor, cutoff as i64])?;
            tx.commit()?;
            Ok(())
        }).await
    }
}

const CHECKPOINT: &str = "INSERT INTO memory_reads (sensor, ts) VALUES (?, ?)
    ON CONFLICT (sensor) DO UPDATE SET ts = excluded.ts WHERE memory_reads.ts < excluded.ts";

#[cfg(test)]
mod tests {
    use super::super::{Store, tests::exercise};

    #[tokio::test]
    async fn in_memory() {
        exercise(&Store::open("duckdb://:memory:").await.unwrap()).await;
    }

    #[tokio::test]
    async fn migrates_a_legacy_file_and_reopens() {
        use super::super::tests::{LEGACY_ROWS, check_legacy};
        use super::{Connection, SCHEMA};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        {
            let conn = Connection::open(&path).unwrap();
            for statement in SCHEMA.iter().chain(LEGACY_ROWS) {
                conn.execute_batch(statement).unwrap();
            }
        }
        let url = format!("duckdb://{}", path.display());
        for _ in 0..2 {
            check_legacy(&Store::open(&url).await.unwrap()).await;
        }
    }
}
