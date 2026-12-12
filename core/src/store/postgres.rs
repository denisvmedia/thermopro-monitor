use anyhow::Result;
use sqlx::Row;
use sqlx::postgres::{PgPool, PgPoolOptions};

use super::{AC_INSERT_PG, LATEST_SQL, SCHEMA, Sensor, history_sql};
use crate::model::{AcSample, Bucket, Sample};

pub struct Postgres {
    pool: PgPool,
}

impl Postgres {
    pub async fn open(url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new().max_connections(4).connect(url).await?;
        for statement in SCHEMA {
            sqlx::query(*statement).execute(&pool).await?;
        }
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
                "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi) VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (sensor, ts) DO UPDATE SET temperature = excluded.temperature, \
                 humidity = excluded.humidity, battery = excluded.battery, rssi = excluded.rssi",
            )
            .bind(&s.sensor)
            .bind(s.ts)
            .bind(s.temperature)
            .bind(s.humidity)
            .bind(s.battery.map(i16::from))
            .bind(s.rssi)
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
                "INSERT INTO samples (sensor, ts, temperature, humidity, battery, rssi) VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (sensor, ts) DO NOTHING",
            )
            .bind(&s.sensor)
            .bind(s.ts)
            .bind(s.temperature)
            .bind(s.humidity)
            .bind(s.battery.map(i16::from))
            .bind(s.rssi)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        }
        tx.commit().await?;
        Ok(added)
    }

    pub async fn samples(&self, sensor: &str, from: i64, limit: i64) -> Result<Vec<Sample>> {
        let rows = sqlx::query(
            "SELECT sensor, ts, temperature, humidity, battery, rssi FROM samples \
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

    pub async fn latest(&self) -> Result<Vec<Sample>> {
        let rows = sqlx::query(LATEST_SQL).fetch_all(&self.pool).await?;
        Ok(rows
            .iter()
            .map(|r| Sample {
                sensor: r.get(0),
                ts: r.get(1),
                temperature: r.get(2),
                humidity: r.get(3),
                battery: r.get::<Option<i16>, _>(4).map(|b| b as u8),
                rssi: r.get(5),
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
            })
            .collect())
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
        let store = Store::open(&url).await.unwrap();
        if let super::super::Store::Postgres(pg) = &store {
            sqlx::query("TRUNCATE samples, sensors, ac_samples")
                .execute(&pg.pool)
                .await
                .unwrap();
        }
        exercise(&store).await;
    }
}
