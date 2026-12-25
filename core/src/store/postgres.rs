use anyhow::Result;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Postgres as Database, QueryBuilder, Row};

use super::ingestion::{self, Write};
use super::{AC_INSERT_PG, LATEST_SQL, SCHEMA, Sensor, StoredLatest, history_sql};
use crate::model::{AcSample, Bucket, Sample};

pub struct Postgres {
    pool: PgPool,
}

impl Postgres {
    pub async fn open(url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new().max_connections(4).connect(url).await?;
        Self::open_pool(pool).await
    }

    async fn open_pool(pool: PgPool) -> Result<Self> {
        let mut tx = pool.begin().await?;
        // Serialize initialization when the server is restarted concurrently.
        sqlx::query("SELECT pg_advisory_xact_lock(817274435279711)")
            .execute(&mut *tx)
            .await?;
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
            sqlx::query("INSERT INTO thermopro_schema VALUES ($1)")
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
            sqlx::query("INSERT INTO sensors (id, name) VALUES ($1, $2) ON CONFLICT (id) DO UPDATE SET name = excluded.name")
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
            "DELETE FROM samples WHERE sensor = $1",
            "DELETE FROM sensors WHERE id = $1",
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
                "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi, co2) VALUES ($1, $2, $3, $4, $5, $6, $7) \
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
                "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi, co2) VALUES ($1, $2, $3, $4, $5, $6, $7) \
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
             WHERE sensor = $1 AND ts >= $2 ORDER BY ts LIMIT $3",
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
            sqlx::query("SELECT ts FROM samples WHERE sensor = $1 AND ts >= $2 ORDER BY ts")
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
        let row = sqlx::query("SELECT ts FROM memory_reads WHERE sensor = $1")
            .bind(sensor)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| r.get(0)))
    }

    pub async fn set_memory_read(&self, sensor: &str, ts: i64) -> Result<()> {
        sqlx::query(
            "INSERT INTO memory_reads (sensor, ts) VALUES ($1, $2) \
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
            sqlx::query(AC_INSERT_PG)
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
        let rows = sqlx::query(LATEST_SQL).fetch_all(&self.pool).await?;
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
        let row = sqlx::query("SELECT min(ts) FROM samples WHERE sensor = $1")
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
        let rows = sqlx::query(sqlx::AssertSqlSafe(history_sql(true)))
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

impl Postgres {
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
                "INSERT INTO recovery_state (sensor, state) VALUES ($1, $2)
                ON CONFLICT (sensor) DO UPDATE SET state = excluded.state",
            )
            .bind(sensor)
            .bind(state)
            .execute(&mut *tx)
            .await?;
        }
        if let Some((sensor, ts)) = &write.checkpoint {
            sqlx::query("INSERT INTO memory_reads (sensor, ts) VALUES ($1, $2) ON CONFLICT (sensor) DO UPDATE SET ts = excluded.ts WHERE memory_reads.ts < excluded.ts")
                .bind(sensor).bind(ts).execute(&mut *tx).await?;
        }
        if let Some(r) = &write.receipt {
            sqlx::query("INSERT INTO ingestion_receipts (collector, id, digest, received_at, added) VALUES ($1, $2, $3, $4, $5)")
                .bind(&r.collector).bind(&r.id).bind(&r.digest)
                .bind(write.received_at).bind(if write.history { added as i64 } else { 0 }).execute(&mut *tx).await?;
            sqlx::query("DELETE FROM ingestion_receipts WHERE received_at < $1")
                .bind(r.prune_before)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(added)
    }

    pub async fn receipt(&self, collector: &str, id: &str) -> Result<Option<(String, i64)>> {
        Ok(sqlx::query_as(
            "SELECT digest, added FROM ingestion_receipts WHERE collector = $1 AND id = $2",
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
            sqlx::query_scalar("SELECT state FROM recovery_state WHERE sensor = $1")
                .bind(sensor)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn forgotten_at(&self, sensor: &str) -> Result<Option<f64>> {
        Ok(
            sqlx::query_scalar("SELECT cutoff FROM forgotten_sensors WHERE sensor = $1")
                .bind(sensor)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn forget_at(&self, sensor: &str, cutoff: f64) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for sql in [
            "DELETE FROM samples WHERE sensor = $1",
            "DELETE FROM sensors WHERE id = $1",
            "DELETE FROM recovery_state WHERE sensor = $1",
        ] {
            sqlx::query(sql).bind(sensor).execute(&mut *tx).await?;
        }
        sqlx::query("INSERT INTO forgotten_sensors (sensor, cutoff) VALUES ($1, $2) ON CONFLICT (sensor) DO UPDATE SET cutoff = excluded.cutoff").bind(sensor).bind(cutoff).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO memory_reads (sensor, ts) VALUES ($1, $2) ON CONFLICT (sensor) DO UPDATE SET ts = excluded.ts WHERE memory_reads.ts < excluded.ts")
            .bind(sensor).bind(cutoff as i64).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Store, tests::exercise};

    /// Runs when THERMOPRO_TEST_POSTGRES names an empty database, as in CI.
    #[tokio::test]
    async fn against_a_real_server() {
        let Ok(url) = std::env::var("THERMOPRO_TEST_POSTGRES") else {
            eprintln!("THERMOPRO_TEST_POSTGRES is not set, skipping");
            return;
        };
        use super::super::tests::{LEGACY_ROWS, check_legacy};
        use super::{PgPool, PgPoolOptions, Postgres, SCHEMA};

        let admin = PgPool::connect(&url).await.unwrap();
        let schema = format!("thermopro_test_{}", uuid::Uuid::new_v4().simple());
        // The only dynamic SQL here is a hex UUID in an identifier we generated.
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
            .execute(&admin)
            .await
            .unwrap();
        let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
        let options = options.options([("search_path", schema.as_str())]);
        let pool = PgPoolOptions::new()
            .connect_with(options.clone())
            .await
            .unwrap();
        for statement in SCHEMA.iter().chain(LEGACY_ROWS) {
            sqlx::query(*statement).execute(&pool).await.unwrap();
        }
        for _ in 0..2 {
            let store = Store::Postgres(Postgres::open_pool(pool.clone()).await.unwrap());
            check_legacy(&store).await;
        }
        pool.close().await;

        let pool = PgPoolOptions::new().connect_with(options).await.unwrap();
        sqlx::query("TRUNCATE samples, sensors, ac_samples, memory_reads")
            .execute(&pool)
            .await
            .unwrap();
        let store = Store::Postgres(Postgres::open_pool(pool.clone()).await.unwrap());
        exercise(&store).await;
        pool.close().await;
        sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
            .execute(&admin)
            .await
            .unwrap();
    }
}
