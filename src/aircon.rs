//! Air conditioners, through a separate service that speaks to them.
//!
//! The service answers GET /api/units with `{"connected": bool, "units":
//! [...]}` and takes changes as POST /api/units/{name} with a JSON body. The
//! infras repository has one for Toshiba's cloud (infrastructure/aircon).
//! This module polls the list, keeps the last answer for the page, stores a
//! sample per unit and interval, and forwards changes.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde_json::Value;

use crate::model::AcSample;

#[derive(Default)]
pub struct Aircon {
    base: String,
    client: Option<reqwest::Client>,
    /// The service's last answer, as it came.
    last: RwLock<Option<Value>>,
}

impl Aircon {
    pub fn new(base: Option<String>) -> Arc<Self> {
        let Some(base) = base else {
            return Arc::new(Self::default());
        };
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .expect("HTTP client");
        Arc::new(Self {
            base: base.trim_end_matches('/').to_string(),
            client: Some(client),
            last: RwLock::new(None),
        })
    }

    pub fn enabled(&self) -> bool {
        self.client.is_some()
    }

    pub fn last(&self) -> Option<Value> {
        self.last.read().unwrap().clone()
    }

    pub async fn refresh(&self) -> anyhow::Result<()> {
        let Some(client) = &self.client else {
            return Ok(());
        };
        let answer: Value = client
            .get(format!("{}/api/units", self.base))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        *self.last.write().unwrap() = Some(answer);
        Ok(())
    }

    /// Forwards a change. Returns the service's status and body.
    pub async fn change(
        &self,
        name: &str,
        body: Value,
        user: Option<&str>,
    ) -> anyhow::Result<(u16, Value)> {
        let Some(client) = &self.client else {
            anyhow::bail!("no air conditioner service configured")
        };
        let mut req = client
            .post(format!("{}/api/units/{}", self.base, urlencode(name)))
            .json(&body)
            // This instance checked that the request came from its own page.
            .header("Sec-Fetch-Site", "same-origin");
        if let Some(user) = user {
            req = req.header("X-Forwarded-User", user);
        }
        let res = req.send().await?;
        let status = res.status().as_u16();
        let body = res.json().await.unwrap_or(Value::Null);
        if status < 300 {
            let _ = self.refresh().await;
        }
        Ok((status, body))
    }

    /// One sample per unit from the last answer.
    pub fn samples(&self, ts: i64) -> Vec<AcSample> {
        let Some(last) = self.last() else {
            return vec![];
        };
        let Some(units) = last.get("units").and_then(Value::as_array) else {
            return vec![];
        };
        units
            .iter()
            .filter_map(|u| {
                Some(AcSample {
                    unit: u.get("name")?.as_str()?.to_string(),
                    ts,
                    on: u.get("status").and_then(Value::as_str).map(|s| s == "ON"),
                    mode: u.get("mode").and_then(Value::as_str).map(str::to_string),
                    target: u.get("temperature").and_then(Value::as_f64),
                    indoor: u.get("indoor_temperature").and_then(Value::as_f64),
                    outdoor: u.get("outdoor_temperature").and_then(Value::as_f64),
                    energy_wh: u.get("energy_wh").and_then(Value::as_f64),
                })
            })
            .collect()
    }
}

pub async fn run(ac: Arc<Aircon>) {
    if !ac.enabled() {
        return;
    }
    let mut failing = false;
    loop {
        match ac.refresh().await {
            Ok(()) if failing => {
                tracing::info!("the air conditioner service answers again");
                failing = false;
            }
            Ok(()) => {}
            Err(e) => {
                if !failing {
                    tracing::warn!("cannot read the air conditioners: {e:#}");
                    failing = true;
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_from_an_answer() {
        let ac = Aircon::new(Some("http://x".into()));
        *ac.last.write().unwrap() = Some(serde_json::json!({
            "connected": true,
            "units": [{"name": "Bedroom", "status": "OFF", "mode": "HEAT", "temperature": 23, "indoor_temperature": 22,
                       "outdoor_temperature": null, "energy_wh": 153600}]
        }));
        let s = ac.samples(60);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].unit, "Bedroom");
        assert_eq!(s[0].on, Some(false));
        assert_eq!(s[0].target, Some(23.0));
        assert_eq!(s[0].outdoor, None);
        assert_eq!(urlencode("Living room"), "Living%20room");
    }
}
