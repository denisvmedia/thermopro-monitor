//! The configuration file: the sensors' names, and optionally a floor plan
//! with the sensors and air conditioners placed on it. JSON, so the page's
//! "Copy layout" output can be pasted in.
//!
//! ```json
//! {
//!   "title": "Home",
//!   "plan": {
//!     "view_box": [0, 0, 400, 300],
//!     "outline": [[0,0],[400,0],[400,300],[0,300]],
//!     "rooms": [
//!       { "id": "living", "name": "Living room", "points": [[0,0],[250,0],[250,300],[0,300]], "label": [125, 30] },
//!       { "id": "balcony", "name": "Balcony", "points": [[250,0],[400,0],[400,120],[250,120]], "outside": true }
//!     ]
//!   },
//!   "sensors": {
//!     "A1B2": { "name": "Living room", "room": "living", "x": 120, "y": 160 },
//!     "C3D4": { "name": "Balcony", "room": "balcony", "x": 320, "y": 60 }
//!   },
//!   "air_conditioners": {
//!     "Living room": { "room": "living", "x": 245, "y": 200, "angle": 90 }
//!   }
//! }
//! ```
//!
//! Every part is optional. Without a plan the page shows one tile per
//! sensor. The sensor key is the four hex digits on the display; the air
//! conditioner key is its name as the air conditioner service reports it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
    #[serde(default)]
    pub sensors: BTreeMap<String, SensorPlace>,
    #[serde(default)]
    pub air_conditioners: BTreeMap<String, AcPlace>,
    /// Thermometers to leave out everywhere, such as a neighbor's: their
    /// readings are neither shown nor recorded.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub ignored: BTreeSet<String>,
    /// The weather service to ask for a forecast. Without it nothing is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<WeatherPlace>,
}

/// A weather service that the person chose, and where home is. The server
/// does not give it out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherPlace {
    /// The address of the forecast, without the place in it.
    pub url: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl WeatherPlace {
    pub fn check(&self) -> Result<()> {
        let url = reqwest::Url::parse(self.url.trim())
            .with_context(|| format!("the weather address {:?}", self.url))?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            bail!("the weather address must start with https:// or http://");
        }
        if !(-90.0..=90.0).contains(&self.latitude) {
            bail!("the latitude must be between -90 and 90");
        }
        if !(-180.0..=180.0).contains(&self.longitude) {
            bail!("the longitude must be between -180 and 180");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// x, y, width, height of the drawing, as in an SVG viewBox.
    pub view_box: [f64; 4],
    /// The outer walls, drawn thicker. Optional.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<[f64; 2]>,
    pub rooms: Vec<Room>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub points: Vec<[f64; 2]>,
    /// Where the name goes; default: the middle of the points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<[f64; 2]>,
    /// Rotation of the name, in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_angle: Option<f64>,
    /// A smaller name, for small rooms.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub small: bool,
    /// A balcony or loggia: colored by its own sensor only, and counted as outside.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorPlace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcPlace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// Which way the unit blows, in degrees; 0 is down the drawing.
    #[serde(default)]
    pub angle: f64,
}

/// "a1:b2" or "A1B2" -> "A1B2"; None unless exactly four hex digits.
pub fn normalize_id(id: &str) -> Option<String> {
    let hex: String = id.chars().filter(|c| *c != ':' && *c != '-').collect();
    (hex.len() == 4 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| hex.to_ascii_uppercase())
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let raw: Config = serde_json::from_str(text)?;
        let mut sensors = BTreeMap::new();
        for (id, place) in raw.sensors {
            let Some(short) = normalize_id(&id) else {
                bail!("sensor ID {id:?} must be the four hex digits on the display, such as A1B2");
            };
            sensors.insert(short, place);
        }
        let mut ignored = BTreeSet::new();
        for id in raw.ignored {
            let Some(short) = normalize_id(&id) else {
                bail!("ignored ID {id:?} must be the four hex digits on the display, such as A1B2");
            };
            ignored.insert(short);
        }
        let config = Config {
            sensors,
            ignored,
            ..raw
        };
        config.check()?;
        Ok(config)
    }

    pub(crate) fn check(&self) -> Result<()> {
        let rooms: Vec<&str> = self
            .plan
            .iter()
            .flat_map(|p| p.rooms.iter().map(|r| r.id.as_str()))
            .collect();
        if let Some(plan) = &self.plan {
            if plan.view_box[2] <= 0.0 || plan.view_box[3] <= 0.0 {
                bail!("plan.view_box needs a positive width and height");
            }
            for r in &plan.rooms {
                if r.points.len() < 3 {
                    bail!("room {:?} needs at least three points", r.id);
                }
            }
            let mut seen = std::collections::HashSet::new();
            for id in &rooms {
                if !seen.insert(id) {
                    bail!("room ID {id:?} is used twice");
                }
            }
        }
        let known = |room: &Option<String>, what: &str| -> Result<()> {
            match room {
                Some(r) if !rooms.contains(&r.as_str()) => {
                    bail!("{what} is in room {r:?}, which the plan does not have")
                }
                _ => Ok(()),
            }
        };
        for (id, s) in &self.sensors {
            known(&s.room, &format!("sensor {id}"))?;
        }
        for (name, a) in &self.air_conditioners {
            known(&a.room, &format!("air conditioner {name:?}"))?;
        }
        if let Some(weather) = &self.weather {
            weather.check()?;
        }
        Ok(())
    }

    /// Short ID -> name, for the sensors that have one.
    pub fn names(&self) -> BTreeMap<String, String> {
        self.sensors
            .iter()
            .filter(|(id, _)| !self.ignored.contains(*id))
            .map(|(id, s)| (id.clone(), s.name.clone().unwrap_or_else(|| id.clone())))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../../examples/config.json");

    #[test]
    fn the_example_parses() {
        let c = Config::parse(EXAMPLE).unwrap();
        assert!(c.plan.is_some());
        assert!(!c.sensors.is_empty());
        assert!(c.names().values().all(|n| !n.is_empty()));
    }

    #[test]
    fn ignored_sensors_have_no_name_and_survive_writing() {
        let c = Config::parse(
            r#"{"sensors": {"A1B2": {"name": "Hall"}, "C3D4": {}}, "ignored": ["a1:b2"]}"#,
        )
        .unwrap();
        assert_eq!(c.names().keys().collect::<Vec<_>>(), ["C3D4"]);
        let text = serde_json::to_string(&c).unwrap();
        assert!(text.contains(r#""ignored":["A1B2"]"#), "{text}");
        assert!(Config::parse(r#"{"ignored": ["hall"]}"#).is_err());
        // Older servers refuse unknown keys, so an empty list is left out.
        let text = serde_json::to_string(&Config::default()).unwrap();
        assert!(!text.contains("ignored"), "{text}");
    }

    #[test]
    fn the_weather_needs_an_address_and_a_place_on_earth() {
        let parse = |url: &str, lat: f64| {
            Config::parse(
                &serde_json::json!({ "weather": { "url": url, "latitude": lat, "longitude": 10.75 } })
                    .to_string(),
            )
        };
        assert!(parse("https://w.example/2.0/complete", 59.91).is_ok());
        assert!(parse("w.example", 59.91).is_err());
        assert!(parse("file:///etc/passwd", 59.91).is_err());
        assert!(parse("https://w.example/", 95.0).is_err());
        assert!(
            !serde_json::to_string(&Config::default())
                .unwrap()
                .contains("weather")
        );
    }

    #[test]
    fn ids_are_normalized() {
        let c = Config::parse(r#"{"sensors": {"a1:b2": {"name": "Balcony"}}}"#).unwrap();
        assert_eq!(c.names()["A1B2"], "Balcony");
        assert!(Config::parse(r#"{"sensors": {"A1B2C3": {}}}"#).is_err());
    }

    #[test]
    fn rooms_must_exist() {
        let plan = r#""plan": {"view_box": [0,0,10,10], "rooms": [{"id": "a", "name": "A", "points": [[0,0],[1,0],[1,1]]}]}"#;
        assert!(
            Config::parse(&format!(
                r#"{{{plan}, "sensors": {{"A1B2": {{"room": "a"}}}}}}"#
            ))
            .is_ok()
        );
        assert!(
            Config::parse(&format!(
                r#"{{{plan}, "sensors": {{"A1B2": {{"room": "b"}}}}}}"#
            ))
            .is_err()
        );
        assert!(Config::parse(r#"{"surprise": 1}"#).is_err());
    }
}
