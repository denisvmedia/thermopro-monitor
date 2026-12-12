use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use duckdb::{Connection, params};

use super::{AC_INSERT_Q, LATEST_SQL, SCHEMA, Sensor, history_sql};
use crate::model::{AcSample, Bucket, Sample};

/// DuckDB is synchronous and allows one writer per file: one connection,
/// used from the blocking thread pool.
pub struct Duck {
    conn: Arc<Mutex<Connection>>,
}

impl Duck {
    pub fn open(path: &str) -> Result<Self> {
        let conn = if path.is_empty() || path == ":memory:" {
            Connection::open_in_memory()?
        } else {
            Connection::open(path)?
        };
        for statement in SCHEMA {
            conn.execute_batch(statement)?;
        }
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
                    "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi) VALUES (?, ?, ?, ?, ?, ?) \
                     ON CONFLICT (sensor, ts) DO UPDATE SET temperature = excluded.temperature, \
                     humidity = excluded.humidity, battery = excluded.battery, rssi = excluded.rssi",
                    params![s.sensor, s.ts, s.temperature, s.humidity, s.battery.map(i16::from), s.rssi],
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
                    "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi) VALUES (?, ?, ?, ?, ?, ?) \
                     ON CONFLICT (sensor, ts) DO NOTHING",
                    params![s.sensor, s.ts, s.temperature, s.humidity, s.battery.map(i16::from), s.rssi],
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
                "SELECT sensor, ts, temperature, humidity, battery, rssi FROM samples \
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

    pub async fn latest(&self) -> Result<Vec<Sample>> {
        self.with(|c| {
            let mut stmt = c.prepare(LATEST_SQL)?;
            let rows = stmt.query_map([], |r| {
                Ok(Sample {
                    sensor: r.get(0)?,
                    ts: r.get(1)?,
                    temperature: r.get(2)?,
                    humidity: r.get(3)?,
                    battery: r.get::<_, Option<i16>>(4)?.map(|b| b as u8),
                    rssi: r.get(5)?,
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
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Store, tests::exercise};

    #[tokio::test]
    async fn in_memory() {
        exercise(&Store::open("duckdb://:memory:").await.unwrap()).await;
    }
}
