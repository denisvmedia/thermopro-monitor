//! Air conditioners, through a separate service that speaks to them.
//!
//! The service answers GET /api/units with `{"connected": bool, "units":
//! [...]}` and takes changes as POST /api/units/{name} with a JSON body. The
//! infras repository has one for Toshiba's cloud (infrastructure/aircon).
//! This module polls the list, keeps the last answer for the page, stores a
//! sample per unit and interval, and forwards changes.
//!
//! A unit confirms a change through its cloud seconds later, sometimes most
//! of a minute. Until then the answer still shows the old state, and a page
//! that showed it would look as if the change did nothing. So a change that
//! the service accepted stays "pending": the page sees the new values, with
//! the unit's field "pending" naming them, until the service reports them or
//! PENDING_FOR passes. Meanwhile the list is polled every 2 seconds.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};
use tokio::sync::Notify;

use crate::model::AcSample;

/// How long an accepted change shows before the service confirms it.
const PENDING_FOR: Duration = Duration::from_secs(90);

struct Pending {
    fields: Map<String, Value>,
    since: Instant,
}

#[derive(Default)]
pub struct Aircon {
    #[cfg_attr(not(feature = "net"), allow(dead_code))]
    base: String,
    #[cfg(feature = "net")]
    client: Option<reqwest::Client>,
    /// The service's last answer, as it came.
    last: RwLock<Option<Value>>,
    /// Accepted changes not yet reported back, by unit name.
    pending: RwLock<HashMap<String, Pending>>,
    /// Wakes the poll loop after a change.
    wake: Notify,
}

/// The same value as far as a unit's state goes: 24 and 24.0 are equal.
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

impl Aircon {
    /// The air conditioners behind the service at `base`, or none. A build
    /// without the `net` feature has none.
    #[cfg(not(feature = "net"))]
    pub fn new(_base: Option<String>) -> Arc<Self> {
        Arc::new(Self::default())
    }

    #[cfg(feature = "net")]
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
            ..Self::default()
        })
    }

    pub fn enabled(&self) -> bool {
        #[cfg(feature = "net")]
        return self.client.is_some();
        #[cfg(not(feature = "net"))]
        false
    }

    pub fn last(&self) -> Option<Value> {
        self.last.read().unwrap().clone()
    }

    /// The last answer with the pending changes applied, for the page.
    /// Drops what the service has confirmed and what waited too long.
    pub fn view(&self) -> Option<Value> {
        self.view_at(Instant::now())
    }

    fn view_at(&self, now: Instant) -> Option<Value> {
        let mut last = self.last()?;
        let mut pending = self.pending.write().unwrap();
        pending.retain(|_, p| now.duration_since(p.since) < PENDING_FOR);
        if let Some(units) = last.get_mut("units").and_then(Value::as_array_mut) {
            for unit in units {
                let Some(name) = unit.get("name").and_then(Value::as_str).map(str::to_string)
                else {
                    continue;
                };
                let Some(p) = pending.get_mut(&name) else {
                    continue;
                };
                p.fields
                    .retain(|k, v| !unit.get(k).is_some_and(|cur| same(cur, v)));
                if p.fields.is_empty() {
                    pending.remove(&name);
                    continue;
                }
                let names: Vec<Value> = p.fields.keys().cloned().map(Value::String).collect();
                for (k, v) in &p.fields {
                    unit[k] = v.clone();
                }
                unit["pending"] = Value::Array(names);
            }
        }
        Some(last)
    }

    fn has_pending(&self) -> bool {
        !self.pending.read().unwrap().is_empty()
    }

    #[cfg(not(feature = "net"))]
    pub async fn refresh(&self) -> anyhow::Result<()> {
        Ok(())
    }

    #[cfg(feature = "net")]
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

    #[cfg(not(feature = "net"))]
    pub async fn change(
        &self,
        _name: &str,
        _body: Value,
        _user: Option<&str>,
    ) -> anyhow::Result<(u16, Value)> {
        anyhow::bail!("this build has no air conditioner support")
    }

    /// Forwards a change. Returns the service's status and body.
    #[cfg(feature = "net")]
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
        let answer = res.json().await.unwrap_or(Value::Null);
        if status < 300 {
            if let Value::Object(fields) = body {
                let mut pending = self.pending.write().unwrap();
                let p = pending.entry(name.to_string()).or_insert_with(|| Pending {
                    fields: Map::new(),
                    since: Instant::now(),
                });
                p.fields.extend(fields);
                p.since = Instant::now();
            }
            self.wake.notify_one();
        }
        Ok((status, answer))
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
        // Every 2 seconds while a change waits for its unit, else every 30;
        // a new change starts a poll at once.
        let pause = if ac.has_pending() { 2 } else { 30 };
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(pause)) => {}
            _ = ac.wake.notified() => {}
        }
    }
}

#[cfg_attr(not(feature = "net"), allow(dead_code))]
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

    #[test]
    fn pending_changes_show_until_confirmed() {
        let ac = Aircon::new(Some("http://x".into()));
        let state = |status: &str, t: i64| serde_json::json!({"connected": true, "units": [{"name": "Kitchen", "status": status, "temperature": t}]});
        *ac.last.write().unwrap() = Some(state("ON", 24));
        let start = Instant::now();
        ac.pending.write().unwrap().insert(
            "Kitchen".into(),
            Pending {
                fields: serde_json::json!({"status": "OFF", "temperature": 22.0})
                    .as_object()
                    .unwrap()
                    .clone(),
                since: start,
            },
        );
        let unit = |v: Value| v["units"][0].clone();
        let u = unit(ac.view_at(start).unwrap());
        assert_eq!(u["status"], "OFF");
        assert_eq!(u["temperature"], 22.0);
        assert_eq!(u["pending"], serde_json::json!(["status", "temperature"]));

        // The cloud confirms the temperature first (as an integer).
        *ac.last.write().unwrap() = Some(state("ON", 22));
        let u = unit(ac.view_at(start).unwrap());
        assert_eq!(u["status"], "OFF");
        assert_eq!(u["pending"], serde_json::json!(["status"]));

        // Then the power: nothing is pending any more.
        *ac.last.write().unwrap() = Some(state("OFF", 22));
        let u = unit(ac.view_at(start).unwrap());
        assert!(u.get("pending").is_none());
        assert!(!ac.has_pending());
    }

    #[test]
    fn pending_changes_expire() {
        let ac = Aircon::new(Some("http://x".into()));
        *ac.last.write().unwrap() = Some(
            serde_json::json!({"connected": true, "units": [{"name": "Kitchen", "status": "ON"}]}),
        );
        let start = Instant::now();
        ac.pending.write().unwrap().insert(
            "Kitchen".into(),
            Pending {
                fields: serde_json::json!({"status": "OFF"})
                    .as_object()
                    .unwrap()
                    .clone(),
                since: start,
            },
        );
        let u = ac.view_at(start + PENDING_FOR).unwrap()["units"][0].clone();
        assert_eq!(u["status"], "ON");
        assert!(u.get("pending").is_none());
    }
}
