//! The data that moves between the scanner, the server and the store.

use serde::{Deserialize, Serialize};

/// The latest reading of one sensor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// The short ID, as on the display: the last two bytes of the address.
    pub sensor: String,
    /// The name from the sensors file, or the short ID.
    pub name: String,
    pub temperature: f64,
    pub humidity: f64,
    /// Carbon dioxide, ppm. Only air monitors measure it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub co2: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rssi: Option<i16>,
    /// Unix time in seconds when the advertisement arrived.
    pub seen: f64,
}

/// One stored row: a sensor's reading for one sample interval.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub sensor: String,
    /// Unix time in seconds, the start of the interval.
    pub ts: i64,
    pub temperature: f64,
    pub humidity: f64,
    pub co2: Option<u16>,
    pub battery: Option<u8>,
    pub rssi: Option<i16>,
}

/// One point of a history query: the averages and extremes in a bucket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bucket {
    /// Unix time in seconds, the start of the bucket.
    pub ts: i64,
    pub temperature: f64,
    pub temperature_min: f64,
    pub temperature_max: f64,
    pub humidity: f64,
    /// The average of the samples that have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub co2: Option<f64>,
}

/// One stored row for an air conditioner, per sample interval.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcSample {
    pub unit: String,
    pub ts: i64,
    pub on: Option<bool>,
    pub mode: Option<String>,
    pub target: Option<f64>,
    pub indoor: Option<f64>,
    pub outdoor: Option<f64>,
    pub energy_wh: Option<f64>,
}
