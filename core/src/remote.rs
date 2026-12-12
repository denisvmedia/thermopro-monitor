//! Reads the sensors through another instance instead of a local adapter.
//!
//! The instance next to the Bluetooth adapter runs with `--scanner local`;
//! this one runs with `--scanner http://that-instance:9102` and pulls its
//! /api/live every few seconds. Each reading keeps the time the scanner
//! heard it, so a pull that brings nothing new changes nothing.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Deserialize;

use crate::live::{HistoryStatus, Live};
use crate::model::Reading;

#[derive(Deserialize)]
pub struct LiveAnswer {
    pub scanning: bool,
    pub readings: Vec<Reading>,
    /// Every thermometer the scanner hears, recorded or not. Missing from
    /// older versions.
    #[serde(default)]
    pub heard: Vec<Reading>,
    #[serde(default)]
    pub thermometer_history: HashMap<String, HistoryStatus>,
    #[serde(default)]
    pub thermometer_history_supported: HashMap<String, bool>,
}

pub async fn run(live: Arc<Live>, base: String) {
    let url = format!("{}/api/live", base.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("HTTP client");
    let mut failing = false;
    loop {
        match pull(&client, &url).await {
            Ok(answer) => {
                live.scanning.store(answer.scanning, Ordering::Relaxed);
                live.set_remote_history_statuses(answer.thermometer_history);
                for (sensor, supported) in answer.thermometer_history_supported {
                    live.note_history_supported(&sensor, supported);
                }
                for r in answer.heard {
                    live.note_heard(r);
                }
                for r in answer.readings {
                    live.merge(r);
                }
                if failing {
                    tracing::info!("the scanner at {base} answers again");
                    failing = false;
                }
            }
            Err(e) => {
                live.scanning.store(false, Ordering::Relaxed);
                live.set_remote_history_statuses(HashMap::new());
                if !failing {
                    tracing::warn!("cannot read the scanner at {base}: {e:#}");
                    failing = true;
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn pull(client: &reqwest::Client, url: &str) -> anyhow::Result<LiveAnswer> {
    Ok(client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}
