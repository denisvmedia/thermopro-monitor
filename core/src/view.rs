//! What the page shows, computed from the answers of the API: the plan, the
//! heat map, the pins, the tiles, the timeline and a room's panel.
//!
//! This is the same computation as in `web/index.html`, written again for
//! the macOS app, which draws natively. Both produce the same [`Scene`] for
//! the fixtures in `parity/`, and the parity tests check that. When a rule
//! changes on the page, it changes here in the same pull request.
//!
//! Numbers and texts follow JavaScript exactly where the page shows them:
//! `toFixed` rounding, `Math.round`, and how numbers turn into text.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

mod comfort;
mod outdoor;

pub use comfort::{Comfort, Factor, HomeTips, Need, Tip};
pub use outdoor::{Outdoor, OutdoorAnswer, outdoor};

/// Seconds without a reading before a sensor counts as silent.
pub const STALE: f64 = 600.0;
/// Columns of the heat map samples in a scene.
pub const HEAT_COLS: usize = 24;

// ---------- inputs: the API answers and what the person chose ----------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ConfigAnswer {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub plan: Option<PlanIn>,
    #[serde(default)]
    pub sensors: BTreeMap<String, Place>,
    #[serde(default)]
    pub air_conditioners: BTreeMap<String, Place>,
    #[serde(default)]
    pub control: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct PlanIn {
    pub view_box: [f64; 4],
    #[serde(default)]
    pub outline: Vec<[f64; 2]>,
    pub rooms: Vec<RoomIn>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct RoomIn {
    pub id: String,
    pub name: String,
    pub points: Vec<[f64; 2]>,
    #[serde(default)]
    pub label: Option<[f64; 2]>,
    #[serde(default)]
    pub label_angle: Option<f64>,
    #[serde(default)]
    pub small: Option<bool>,
    #[serde(default)]
    pub outside: Option<bool>,
}

/// A sensor's or an air conditioner's entry in the config or in a layout
/// drawn in the browser. `name_set` tells a missing name from a null one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub name: Option<String>,
    pub name_set: bool,
    pub room: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub angle: Option<f64>,
}

impl<'de> Deserialize<'de> for Place {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let num = |k: &str| v.get(k).and_then(Value::as_f64);
        Ok(Place {
            name: v.get("name").and_then(Value::as_str).map(str::to_string),
            name_set: v.get("name").is_some(),
            room: v.get("room").and_then(Value::as_str).map(str::to_string),
            x: num("x"),
            y: num("y"),
            angle: num("angle"),
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SensorsAnswer {
    pub now: f64,
    #[serde(default)]
    pub scanning: bool,
    #[serde(default)]
    pub sensors: Vec<SensorIn>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SensorIn {
    pub sensor: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub reading: Option<ReadingIn>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReadingIn {
    pub temperature: f64,
    pub humidity: f64,
    #[serde(default)]
    pub co2: Option<f64>,
    #[serde(default)]
    pub battery: Option<f64>,
    #[serde(default)]
    pub rssi: Option<f64>,
    pub seen: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TimelineAnswer {
    pub from: f64,
    pub to: f64,
    pub step: f64,
    #[serde(default)]
    pub sensors: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AcAnswer {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub units: Vec<AcIn>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AcIn {
    pub name: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub temperature: Option<f64>,
    #[serde(default)]
    pub fan_mode: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HistoryAnswer {
    pub from: f64,
    pub to: f64,
    pub step: f64,
    #[serde(default)]
    pub points: Vec<HistoryPoint>,
    /// `[temperature, humidity]` per point, smoothed for the line. An
    /// older server sends none, and the line follows the points.
    #[serde(default)]
    pub smooth: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HistoryPoint {
    pub ts: f64,
    pub temperature: f64,
    pub humidity: f64,
    #[serde(default)]
    pub co2: Option<f64>,
    pub temperature_min: f64,
    pub temperature_max: f64,
}

/// A layout drawn in the browser (or in the app) and not yet in the config.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Layout {
    #[serde(default)]
    pub plan: Option<PlanIn>,
    #[serde(default)]
    pub sensors: BTreeMap<String, Place>,
    #[serde(default)]
    pub air_conditioners: BTreeMap<String, Place>,
}

/// What the person chose: the layer, the slider position, the room.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ViewIn {
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub idx: Option<usize>,
    #[serde(default)]
    pub sel: Option<String>,
    #[serde(default)]
    pub layout: Option<Layout>,
    /// Columns of heat map samples; the parity scenes use [`HEAT_COLS`],
    /// the app asks for more to draw a smooth map.
    #[serde(default)]
    pub heat_cols: Option<usize>,
    /// Temperatures in degrees Fahrenheit: the texts, and the numbers of
    /// the heat map, the legend and the timeline.
    #[serde(default)]
    pub fahrenheit: bool,
}

/// Everything a scene is built from.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub config: ConfigAnswer,
    pub sensors: SensorsAnswer,
    pub timeline: Option<TimelineAnswer>,
    pub ac: Option<AcAnswer>,
    /// The history of the selected room's sensor, for its chart.
    pub history: Option<HistoryAnswer>,
    pub weather: Option<crate::weather::WeatherAnswer>,
    pub view: ViewIn,
}

// ---------- output ----------

#[derive(Debug, Clone, Serialize)]
pub struct Scene {
    pub title: String,
    pub status: String,
    pub layer: String,
    pub auto: bool,
    pub view_box: [f64; 4],
    pub outline: Vec<[f64; 2]>,
    pub rooms: Vec<RoomOut>,
    pub heat: Heat,
    pub pins: Vec<Pin>,
    pub air_conditioners: Vec<AcOut>,
    /// What to do in the whole home.
    pub tips: HomeTips,
    /// How it is outside and what to wear, with a weather service.
    pub outdoor: Option<Outdoor>,
    pub top: Vec<Tile>,
    pub legend: Legend,
    pub timeline: Option<TimelineOut>,
    pub panel: Option<Value>,
    pub chart: Option<Chart>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RoomOut {
    pub id: String,
    pub name: String,
    pub points: Vec<[f64; 2]>,
    pub label: [f64; 2],
    pub label_angle: f64,
    pub small: bool,
    pub outside: bool,
    pub selected: bool,
    /// How the room feels; none outside and without a plan.
    pub comfort: Option<Comfort>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Heat {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Option<HeatCell>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HeatCell {
    pub room: String,
    pub v: f64,
    pub alpha: f64,
    pub color: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Pin {
    pub sensor: String,
    pub room: Option<String>,
    pub at: [f64; 2],
    pub text: String,
    pub sub: String,
    pub dot: String,
    pub stale: bool,
    pub low_battery: bool,
    /// Percent; 1 is low. Null without a reading.
    pub battery: Option<f64>,
    /// Only from an air monitor.
    pub co2: Option<String>,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AcOut {
    pub name: String,
    pub room: Option<String>,
    pub at: [f64; 2],
    pub angle: f64,
    pub on: bool,
    pub past: bool,
    pub cool: bool,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Tile {
    pub icon: String,
    pub background: String,
    pub color: String,
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Legend {
    pub min: String,
    pub max: String,
    pub stops: Vec<(f64, String)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelineOut {
    pub n: usize,
    /// The start of the first step and the step, in seconds: the period
    /// the timeline covers is `n * step` from `from`.
    pub from: f64,
    pub step: f64,
    pub idx: usize,
    pub live: bool,
    pub series: Vec<Option<f64>>,
    pub lo: f64,
    pub hi: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Chart {
    pub n: usize,
    /// The span the `n` slots cover, in Unix seconds.
    pub from: f64,
    pub to: f64,
    pub temperature: Vec<Option<f64>>,
    pub humidity: Vec<Option<f64>>,
    /// Water in air, as the relative humidity it would give at the average
    /// temperature, on the humidity scale.
    pub water: Vec<Option<f64>>,
    /// The same three series smoothed, to draw the lines. The numbers come
    /// from the series above.
    pub temperature_line: Vec<Option<f64>>,
    pub humidity_line: Vec<Option<f64>>,
    pub water_line: Vec<Option<f64>>,
    pub lo: f64,
    pub hi: f64,
    pub hl: f64,
    pub hh: f64,
    pub min: String,
    pub max: String,
    pub water_range: String,
    /// Carbon dioxide on its own scale, when the sensor measures it.
    pub co2: Option<Co2Chart>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Co2Chart {
    /// Parts per million per slot, and the same joined for the line.
    pub values: Vec<Option<f64>>,
    pub line: Vec<Option<f64>>,
    pub lo: f64,
    pub hi: f64,
    pub range: String,
}

/// A chart to zoom and move in: the scene's chart, with what an app needs
/// to fit the scales to the part on screen and to show one moment.
#[derive(Debug, Clone, Serialize)]
pub struct ChartData {
    #[serde(flatten)]
    pub chart: Chart,
    /// Water in air in g/m³, per slot.
    pub grams: Vec<Option<f64>>,
    /// The lowest and the highest temperature of each slot.
    pub low: Vec<Option<f64>>,
    pub high: Vec<Option<f64>>,
}

pub fn to_fahrenheit(celsius: f64) -> f64 {
    celsius * 1.8 + 32.0
}

// ---------- JavaScript-compatible numbers ----------

/// `Math.round`: halves go up.
pub fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Rounds to 4 decimals, as the scene stores numbers.
pub fn r4(v: f64) -> f64 {
    js_round(v * 1e4) / 1e4
}

fn pt4(p: [f64; 2]) -> [f64; 2] {
    [r4(p[0]), r4(p[1])]
}

/// `Number.prototype.toFixed`: the exact value of the double, rounded to
/// `digits` decimals with halves away from zero, and a minus sign for any
/// negative number, even when it rounds to zero.
pub fn to_fixed(v: f64, digits: usize) -> String {
    let neg = v < 0.0;
    let long = format!("{:.*}", digits + 25, v.abs());
    let (int, frac) = long.split_once('.').unwrap_or((&long, ""));
    let mut ds: Vec<u8> = int
        .bytes()
        .chain(frac.bytes().take(digits))
        .map(|b| b - b'0')
        .collect();
    if frac.as_bytes().get(digits).is_some_and(|&b| b >= b'5') {
        let mut i = ds.len();
        loop {
            if i == 0 {
                ds.insert(0, 1);
                break;
            }
            i -= 1;
            if ds[i] == 9 {
                ds[i] = 0;
            } else {
                ds[i] += 1;
                break;
            }
        }
    }
    let split = ds.len() - digits;
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.extend(ds[..split].iter().map(|d| (b'0' + d) as char));
    if digits > 0 {
        out.push('.');
        out.extend(ds[split..].iter().map(|d| (b'0' + d) as char));
    }
    out
}

fn co2_text(c: f64) -> String {
    fmt(Some(c), 0) + " ppm"
}

/// How the air is at this CO₂, in ppm.
fn co2_feel(c: f64) -> &'static str {
    match c {
        c if c < 1000.0 => "fresh",
        c if c <= 2000.0 => "stuffy",
        _ => "bad",
    }
}

/// The page's `fmt`: one decimal by default, "–" for no value.
pub fn fmt(v: Option<f64>, digits: usize) -> String {
    match v {
        Some(v) if !v.is_nan() => to_fixed(v, digits),
        _ => "–".into(),
    }
}

/// A number as JavaScript turns it into text: `1`, `0.3`, `22.5`.
pub fn js_num(v: f64) -> String {
    format!("{v}")
}

// ---------- colors ----------

pub struct Scale {
    pub min: f64,
    pub max: f64,
    pub unit: &'static str,
    pub stops: &'static [(f64, &'static str)],
}

pub const TEMPERATURE: Scale = Scale {
    min: 0.0,
    max: 28.0,
    unit: "°",
    stops: &[
        (0.0, "#5a3fb0"),
        (8.0, "#3f6fd8"),
        (16.0, "#4fb3e8"),
        (20.0, "#6fe0c0"),
        (22.0, "#c8e86a"),
        (24.0, "#ffd25a"),
        (26.0, "#ff8a4c"),
        (28.0, "#ff4f6a"),
    ],
};

pub const HUMIDITY: Scale = Scale {
    min: 20.0,
    max: 80.0,
    unit: "%",
    stops: &[
        (20.0, "#f2b56b"),
        (35.0, "#f6e08a"),
        (45.0, "#8fe3b0"),
        (55.0, "#5cc8ff"),
        (65.0, "#4c8cf0"),
        (80.0, "#6a4ff0"),
    ],
};

pub fn scale(layer: &str) -> &'static Scale {
    if layer == "h" {
        &HUMIDITY
    } else {
        &TEMPERATURE
    }
}

fn hex(h: &str) -> [f64; 3] {
    [1, 3, 5].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64)
}

/// The color of a value on a layer's scale, as RGB 0-255 plus alpha.
pub fn color(v: f64, layer: &str, alpha: f64) -> [f64; 4] {
    let st = scale(layer).stops;
    let with = |c: [f64; 3]| [c[0], c[1], c[2], alpha];
    if v <= st[0].0 {
        return with(hex(st[0].1));
    }
    for i in 1..st.len() {
        if v <= st[i].0 {
            let k = (v - st[i - 1].0) / (st[i].0 - st[i - 1].0);
            let (a, b) = (hex(st[i - 1].1), hex(st[i].1));
            return with([0, 1, 2].map(|j| js_round(a[j] + (b[j] - a[j]) * k)));
        }
    }
    with(hex(st[st.len() - 1].1))
}

/// A color as the page writes it: `rgba(200,232,106,1)`.
pub fn css(c: [f64; 4]) -> String {
    format!(
        "rgba({},{},{},{})",
        js_num(c[0]),
        js_num(c[1]),
        js_num(c[2]),
        js_num(c[3])
    )
}

// ---------- geometry ----------

/// Whether point p is inside a polygon (even-odd rule).
pub fn inside(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut c = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let ([xi, yi], [xj, yj]) = (poly[i], poly[j]);
        if (yi > p[1]) != (yj > p[1]) && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

/// The average of a polygon's corners, where a room's name goes by default.
pub fn centroid(poly: &[[f64; 2]]) -> [f64; 2] {
    let n = poly.len() as f64;
    [
        poly.iter().fold(0.0, |a, p| a + p[0]) / n,
        poly.iter().fold(0.0, |a, p| a + p[1]) / n,
    ]
}

/// Grams of water in a cubic meter of air, from temperature and relative
/// humidity (Magnus formula for the saturation pressure).
pub fn abs_hum(t: f64, h: f64) -> f64 {
    (6.112 * ((17.67 * t) / (t + 243.5)).exp() * h * 2.1674) / (273.15 + t)
}

/// How long ago, as the page says it.
pub fn ago(s: f64) -> String {
    if s < 90.0 {
        "now".into()
    } else if s < 3600.0 {
        format!("{} min ago", js_num(js_round(s / 60.0)))
    } else if s < 172800.0 {
        format!("{} h ago", js_num(js_round(s / 3600.0)))
    } else {
        format!("{} d ago", js_num(js_round(s / 86400.0)))
    }
}

// ---------- the model the page keeps ----------

#[derive(Debug, Clone)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub points: Vec<[f64; 2]>,
    pub label: [f64; 2],
    pub label_angle: f64,
    pub small: bool,
    pub outside: bool,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub view_box: [f64; 4],
    pub outline: Vec<[f64; 2]>,
    pub rooms: Vec<Room>,
    /// No plan in the config: one square room per sensor.
    pub auto: bool,
}

struct Timeline {
    n: usize,
    from: f64,
    step: f64,
    t: Vec<(String, Vec<Option<f64>>)>,
    h: Vec<(String, Vec<Option<f64>>)>,
    c: Vec<(String, Vec<Option<f64>>)>,
}

/// The state of the page after loading, as `state` in `web/index.html`.
pub struct Model<'a> {
    pub input: &'a Input,
    pub plan: Plan,
    pub layer: String,
    pub idx: Option<usize>,
    pub sel: Option<String>,
    timeline: Option<Timeline>,
}

pub struct SensorPlace {
    pub room: Option<String>,
    pub at: Option<[f64; 2]>,
}

pub struct AcPlace {
    pub room: Option<String>,
    pub at: [f64; 2],
    pub angle: f64,
}

struct Placed {
    room: Option<String>,
    at: [f64; 2],
    v: f64,
}

/// The outside walls for the temperature, with an outside sensor: the
/// outline and the walls of outside rooms, the outside average, and how
/// far into a room it reaches.
struct Outside {
    edges: Vec<([f64; 2], [f64; 2])>,
    v: f64,
    reach: f64,
}

/// An air conditioner that heats or cools now, at the point in front of
/// it where its air goes.
struct AcHeat {
    room: Option<String>,
    mode: String,
    target: Option<f64>,
    /// How far its air goes against a medium fan.
    reach: f64,
    at: [f64; 2],
}

/// As FAN_REACH on the page.
fn fan_reach(fan: Option<&str>) -> f64 {
    match fan {
        Some("QUIET") => 0.5,
        Some("LOW") => 0.65,
        Some("MEDIUM_LOW") => 0.8,
        Some("MEDIUM_HIGH") => 1.2,
        Some("HIGH") => 1.4,
        _ => 1.0,
    }
}

/// The distance from point p to the segment a-b.
fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l != 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

impl<'a> Model<'a> {
    pub fn new(input: &'a Input) -> Self {
        let timeline = input.timeline.as_ref().map(|d| {
            let n = js_round((d.to - d.from) / d.step).max(0.0) as usize;
            let mut t = Vec::new();
            let mut h = Vec::new();
            let mut c = Vec::new();
            for (id, buckets) in &d.sensors {
                let mut ta = vec![None; n];
                let mut ha = vec![None; n];
                let mut ca = vec![None; n];
                for b in buckets.as_array().into_iter().flatten() {
                    let ts = b.get("ts").and_then(Value::as_f64).unwrap_or(f64::NAN);
                    let i = ((ts - d.from) / d.step).floor();
                    if i >= 0.0 && (i as usize) < n {
                        ta[i as usize] = b.get("temperature").and_then(Value::as_f64);
                        ha[i as usize] = b.get("humidity").and_then(Value::as_f64);
                        ca[i as usize] = b.get("co2").and_then(Value::as_f64);
                    }
                }
                t.push((id.clone(), ta));
                h.push((id.clone(), ha));
                c.push((id.clone(), ca));
            }
            Timeline {
                n,
                from: d.from,
                step: d.step,
                t,
                h,
                c,
            }
        });
        let mut m = Model {
            input,
            plan: Plan {
                view_box: [0.0; 4],
                outline: vec![],
                rooms: vec![],
                auto: true,
            },
            layer: input.view.layer.clone().unwrap_or_else(|| "t".into()),
            idx: timeline.as_ref().map(|t| t.n.saturating_sub(1)),
            sel: input.view.sel.clone(),
            timeline,
        };
        m.plan = m.build_plan();
        if let Some(i) = input.view.idx {
            m.idx = Some(i);
        }
        // With no room chosen the first room with a sensor is, as on the
        // page; a sensor's ID (the desktop app's choice) stays as it is.
        let names_sensor = input
            .sensors
            .sensors
            .iter()
            .any(|s| Some(&s.sensor) == m.sel.as_ref());
        if !names_sensor && !m.plan.rooms.iter().any(|r| Some(&r.id) == m.sel.as_ref()) {
            let with_sensor = input
                .sensors
                .sensors
                .iter()
                .find_map(|s| m.sensor_place(&s.sensor).room);
            m.sel = with_sensor.or_else(|| m.plan.rooms.first().map(|r| r.id.clone()));
        }
        m
    }

    fn layout(&self) -> Option<&Layout> {
        self.input.view.layout.as_ref()
    }

    fn build_plan(&self) -> Plan {
        let src = self
            .layout()
            .and_then(|l| l.plan.as_ref())
            .or(self.input.config.plan.as_ref());
        if let Some(src) = src {
            let rooms = src
                .rooms
                .iter()
                .map(|r| Room {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    points: r.points.clone(),
                    label: r.label.unwrap_or_else(|| centroid(&r.points)),
                    label_angle: r.label_angle.unwrap_or(0.0),
                    small: r.small.unwrap_or(false),
                    outside: r.outside.unwrap_or(false),
                })
                .collect();
            return Plan {
                view_box: src.view_box,
                outline: src.outline.clone(),
                rooms,
                auto: false,
            };
        }
        let ids: Vec<&str> = self
            .input
            .sensors
            .sensors
            .iter()
            .map(|s| s.sensor.as_str())
            .collect();
        let n = ids.len().max(1);
        let cols = (n as f64).sqrt().ceil() as usize;
        let (w, h) = (120.0, 100.0);
        let rooms = ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let x = (i % cols) as f64 * w;
                let y = (i / cols) as f64 * h;
                Room {
                    id: format!("s-{id}"),
                    name: self.sensor_name(id),
                    points: vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
                    label: [x + w / 2.0, y + 18.0],
                    label_angle: 0.0,
                    small: false,
                    outside: false,
                }
            })
            .collect();
        Plan {
            view_box: [0.0, 0.0, cols as f64 * w, n.div_ceil(cols) as f64 * h],
            outline: vec![],
            rooms,
            auto: true,
        }
    }

    pub fn sensor_name(&self, id: &str) -> String {
        let saved = self.layout().and_then(|l| l.sensors.get(id));
        let c = match saved {
            Some(s) if s.name_set => Some(s),
            _ => self.input.config.sensors.get(id),
        };
        c.and_then(|c| c.name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| {
                self.input
                    .sensors
                    .sensors
                    .iter()
                    .find(|s| s.sensor == id)
                    .and_then(|s| s.name.clone())
                    .filter(|n| !n.is_empty())
            })
            .unwrap_or_else(|| id.to_string())
    }

    fn room(&self, id: Option<&str>) -> Option<&Room> {
        id.and_then(|id| self.plan.rooms.iter().find(|r| r.id == id))
    }

    fn room_at(&self, p: [f64; 2]) -> Option<&Room> {
        self.plan.rooms.iter().find(|r| inside(p, &r.points))
    }

    pub fn sensor_place(&self, id: &str) -> SensorPlace {
        let saved = self.layout().and_then(|l| l.sensors.get(id));
        let empty = Place::default();
        let c = saved
            .or_else(|| self.input.config.sensors.get(id))
            .unwrap_or(&empty);
        let mut room = c.room.clone();
        let mut at = match (c.x, c.y) {
            (Some(x), Some(y)) => Some([x, y]),
            _ => None,
        };
        if self.plan.auto {
            room = Some(format!("s-{id}"));
        }
        let r = self.room(room.as_deref()).cloned();
        if at.is_none()
            && let Some(r) = &r
        {
            at = Some([r.label[0], r.label[1] + 30.0]);
        }
        if let (Some(p), None) = (at, &r) {
            room = self.room_at(p).map(|x| x.id.clone());
        }
        SensorPlace { room, at }
    }

    pub fn ac_place(&self, name: &str) -> Option<AcPlace> {
        let saved = self.layout().and_then(|l| l.air_conditioners.get(name));
        let c = saved.or_else(|| self.input.config.air_conditioners.get(name))?;
        let (x, y) = (c.x?, c.y?);
        let room = c
            .room
            .clone()
            .or_else(|| self.room_at([x, y]).map(|r| r.id.clone()));
        Some(AcPlace {
            room,
            at: [x, y],
            angle: c.angle.unwrap_or(0.0),
        })
    }

    fn is_outside(&self, room: Option<&str>) -> bool {
        self.room(room).is_some_and(|r| r.outside)
    }

    fn reading(&self, id: &str) -> Option<&ReadingIn> {
        self.input
            .sensors
            .sensors
            .iter()
            .find(|s| s.sensor == id)?
            .reading
            .as_ref()
    }

    fn live(&self) -> bool {
        match (&self.timeline, self.idx) {
            (Some(tl), Some(i)) => i + 1 >= tl.n,
            _ => true,
        }
    }

    /// A sensor's value at the slider position: the live reading at "now",
    /// otherwise the timeline bucket or the nearest earlier one.
    /// A temperature on the person's scale.
    fn degrees(&self, celsius: f64) -> f64 {
        if self.input.view.fahrenheit {
            to_fahrenheit(celsius)
        } else {
            celsius
        }
    }

    /// A value of the shown layer on the person's scale.
    fn shown(&self, v: f64) -> f64 {
        if self.layer == "t" {
            self.degrees(v)
        } else {
            v
        }
    }

    fn degrees_text(&self, celsius: Option<f64>, digits: usize) -> String {
        celsius.map_or("–".into(), |c| fmt(Some(self.degrees(c)), digits) + "°")
    }

    pub fn value_at(&self, id: &str, layer: &str) -> Option<f64> {
        if self.live() {
            let r = self.reading(id)?;
            return match layer {
                "t" => Some(r.temperature),
                "c" => r.co2,
                _ => Some(r.humidity),
            };
        }
        let tl = self.timeline.as_ref()?;
        let arrs = match layer {
            "t" => &tl.t,
            "c" => &tl.c,
            _ => &tl.h,
        };
        let arr = &arrs.iter().find(|(k, _)| k == id)?.1;
        let idx = self.idx?;
        (0..=idx.min(arr.len().saturating_sub(1)))
            .rev()
            .find_map(|i| arr.get(i).copied().flatten())
    }

    fn heat_sensors(&self) -> Vec<Placed> {
        self.input
            .sensors
            .sensors
            .iter()
            .filter_map(|s| {
                let pl = self.sensor_place(&s.sensor);
                Some(Placed {
                    room: pl.room,
                    at: pl.at?,
                    v: self.value_at(&s.sensor, &self.layer)?,
                })
            })
            .collect()
    }

    /// The heat map at point p of a room, as `heatAt` on the page.
    fn outside(&self, placed: &[Placed]) -> Option<Outside> {
        let outdoor: Vec<&Placed> = placed
            .iter()
            .filter(|s| self.is_outside(s.room.as_deref()))
            .collect();
        if self.layer != "t" || outdoor.is_empty() {
            return None;
        }
        let mut edges = Vec::new();
        let polys = std::iter::once(&self.plan.outline).chain(
            self.plan
                .rooms
                .iter()
                .filter(|r| r.outside)
                .map(|r| &r.points),
        );
        for poly in polys {
            for i in 0..poly.len() {
                edges.push((poly[i], poly[(i + 1) % poly.len()]));
            }
        }
        let vb = self.plan.view_box;
        Some(Outside {
            edges,
            v: outdoor.iter().fold(0.0, |a, s| a + s.v) / outdoor.len() as f64,
            reach: 0.04 * vb[2].max(vb[3]),
        })
    }

    /// As heatSensors on the page: the air conditioners that heat or cool
    /// now, on the temperature layer.
    fn ac_heat(&self) -> Vec<AcHeat> {
        if self.layer != "t" || !self.live() {
            return Vec::new();
        }
        let u = (self.plan.view_box[2] * self.plan.view_box[3] / (440.0 * 528.0)).sqrt();
        self.input
            .ac
            .iter()
            .flat_map(|a| &a.units)
            .filter_map(|a| {
                let pl = self.ac_place(&a.name)?;
                let mode = a.mode.clone().unwrap_or_default();
                if a.status.as_deref() != Some("ON")
                    || !["HEAT", "COOL", "AUTO"].contains(&mode.as_str())
                {
                    return None;
                }
                let r = pl.angle.to_radians();
                Some(AcHeat {
                    room: pl.room,
                    mode,
                    target: a.temperature,
                    reach: fan_reach(a.fan_mode.as_deref()),
                    at: [pl.at[0] - r.sin() * 20.0 * u, pl.at[1] + r.cos() * 20.0 * u],
                })
            })
            .collect()
    }

    /// As heatAt on the page: inverse distance weighting over the indoor
    /// sensors, pulled toward the room's own; a room without a sensor
    /// takes the weighted average around it; near an outside wall the
    /// temperature leans toward the outside average; in front of an air
    /// conditioner that heats or cools, it is near its target.
    fn heat_at(
        &self,
        p: [f64; 2],
        room: &Room,
        placed: &[Placed],
        outside: Option<&Outside>,
        acs: &[AcHeat],
    ) -> Option<(f64, f64)> {
        let own: Vec<&Placed> = placed
            .iter()
            .filter(|s| s.room.as_deref() == Some(&room.id))
            .collect();
        let indoor: Vec<&Placed> = placed
            .iter()
            .filter(|s| !self.is_outside(s.room.as_deref()))
            .collect();
        let pool = if room.outside { &own } else { &indoor };
        if pool.is_empty() {
            return None;
        }
        let (mut num, mut den) = (0.0, 0.0);
        for s in pool {
            let w = 1.0 / ((s.at[0] - p[0]).powi(2) + (s.at[1] - p[1]).powi(2) + 400.0);
            num += w * s.v;
            den += w;
        }
        let idw = num / den;
        let mut v = idw;
        if !own.is_empty() {
            let ov = own.iter().fold(0.0, |a, s| a + s.v) / own.len() as f64;
            v = if room.outside {
                ov
            } else {
                0.72 * ov + 0.28 * idw
            };
        }
        if let Some(o) = outside
            && !room.outside
            && !o.edges.is_empty()
        {
            let d = o
                .edges
                .iter()
                .fold(f64::INFINITY, |d, (a, b)| d.min(seg_dist(p, *a, *b)));
            v += ((o.v - v) * 0.1).clamp(-2.0, 2.0) * (-d / o.reach).exp();
        }
        let vb = self.plan.view_box;
        let ac_reach = 0.08 * vb[2].max(vb[3]);
        for a in acs.iter().filter(|a| a.room.as_deref() == Some(&room.id)) {
            let heats = a.mode == "HEAT" || (a.mode == "AUTO" && a.target.is_none_or(|t| t > v));
            let step = if heats { 1.0 } else { -1.0 };
            let mut air = match a.target {
                Some(t) => t + step,
                None => v + 2.0 * step,
            };
            if a.mode == "HEAT" {
                air = air.max(v);
            }
            if a.mode == "COOL" {
                air = air.min(v);
            }
            let d = (p[0] - a.at[0]).hypot(p[1] - a.at[1]);
            v += (air - v) * (-d / (ac_reach * a.reach)).exp();
        }
        Some((v, 1.0))
    }

    fn top_items(&self) -> Vec<Tile> {
        let vals = |layer: &str, out: bool| -> Vec<f64> {
            self.input
                .sensors
                .sensors
                .iter()
                .filter(|s| self.is_outside(self.sensor_place(&s.sensor).room.as_deref()) == out)
                .filter_map(|s| self.value_at(&s.sensor, layer))
                .collect()
        };
        let avg = |a: Vec<f64>| {
            (!a.is_empty()).then(|| a.iter().fold(0.0, |x, y| x + y) / a.len() as f64)
        };
        let (tin, tout, hin, cin) = (
            avg(vals("t", false)),
            avg(vals("t", true)),
            avg(vals("h", false)),
            avg(vals("c", false)),
        );
        let tile = |icon: &str, bg: &str, fg: &str, v: String, k: String| Tile {
            icon: icon.into(),
            background: bg.into(),
            color: fg.into(),
            value: v,
            label: k,
        };
        let deg = |v: Option<f64>| self.degrees_text(v, 1);
        // Without a sensor outside the forecast has the temperature. Its
        // word goes only with the temperature that it is about.
        let sky = self
            .outdoor()
            .filter(|o| !o.factors.is_empty())
            .filter(|o| tout.is_none() || o.value == deg(tout));
        let feel = |place: &str| match &sky {
            Some(o) => format!("{place}, {}", o.factors[0].feel),
            None => place.into(),
        };
        let mut items = vec![
            tile(
                "i-home",
                "#2a3f58",
                "var(--warm)",
                deg(tin),
                "Inside, average".into(),
            ),
            tile(
                "i-cloud",
                "#22385a",
                "var(--cool)",
                match (tout, &sky) {
                    (None, Some(o)) => o.value.clone(),
                    _ => deg(tout),
                },
                match (tout, &sky) {
                    (Some(_), _) => feel("Outside"),
                    (None, Some(_)) => feel("Forecast"),
                    (None, None) => "No outside sensor".into(),
                },
            ),
            tile(
                "i-drop",
                "#1f4050",
                match hin {
                    None => "var(--muted)",
                    Some(h) if (40.0..=60.0).contains(&h) => "var(--ok)",
                    _ => "var(--warn)",
                },
                hin.map_or("–".into(), |h| fmt(Some(h), 0) + "%"),
                match hin {
                    None => "Humidity",
                    Some(h) if h < 40.0 => "Humidity, dry",
                    Some(h) if h > 60.0 => "Humidity, damp",
                    _ => "Humidity, comfy",
                }
                .into(),
            ),
        ];
        if let Some(c) = cin {
            let feel = co2_feel(c);
            items.push(tile(
                "i-co2",
                "#33294d",
                match feel {
                    "fresh" => "var(--ok)",
                    "stuffy" => "var(--warn)",
                    _ => "var(--bad)",
                },
                co2_text(c),
                format!("CO₂, {feel}"),
            ));
        }
        let ac = self.input.ac.as_ref();
        let acs = ac.map_or(&[][..], |a| &a.units[..]);
        let on: Vec<&AcIn> = acs
            .iter()
            .filter(|a| a.status.as_deref() == Some("ON"))
            .collect();
        let low = self
            .input
            .sensors
            .sensors
            .iter()
            .filter(|s| s.reading.as_ref().and_then(|r| r.battery) == Some(1.0))
            .count();
        if ac.is_some_and(|a| a.enabled) {
            let connected = ac.is_some_and(|a| a.connected);
            items.push(tile(
                "i-ac",
                "#3a2f3f",
                if on.is_empty() {
                    "var(--muted)"
                } else {
                    "var(--warm)"
                },
                format!("{} of {}", on.len(), acs.len()),
                if !connected {
                    "Air conditioners offline".into()
                } else if !on.is_empty() {
                    on.iter()
                        .map(|a| a.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                        + " on"
                } else {
                    "Air conditioners off".into()
                },
            ));
        } else if low > 0 {
            items.push(tile(
                "i-bat",
                "#3f2a30",
                "var(--bad)",
                low.to_string(),
                "Battery low".into(),
            ));
        } else {
            let now = self.input.sensors.now;
            let live = self
                .input
                .sensors
                .sensors
                .iter()
                .filter(|s| s.reading.as_ref().is_some_and(|r| now - r.seen <= STALE))
                .count();
            items.push(tile(
                "i-signal",
                "#1f3a3a",
                "var(--ok)",
                live.to_string(),
                "Sensors live".into(),
            ));
        }
        items
    }

    fn spark(&self) -> Option<TimelineOut> {
        let tl = self.timeline.as_ref()?;
        let arrs: Vec<&Vec<Option<f64>>> = (if self.layer == "t" { &tl.t } else { &tl.h })
            .iter()
            .filter(|(id, _)| !self.is_outside(self.sensor_place(id).room.as_deref()))
            .map(|(_, a)| a)
            .collect();
        let series: Vec<Option<f64>> = (0..tl.n)
            .map(|i| {
                let v: Vec<f64> = arrs.iter().filter_map(|a| a[i]).collect();
                (!v.is_empty()).then(|| v.iter().fold(0.0, |a, b| a + b) / v.len() as f64)
            })
            .collect();
        let real: Vec<f64> = series.iter().flatten().copied().collect();
        let lo = real.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = real.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let idx = self.idx.unwrap_or(0);
        Some(TimelineOut {
            n: tl.n,
            from: tl.from,
            step: tl.step,
            idx,
            live: idx + 1 >= tl.n,
            series: series
                .into_iter()
                .map(|v| v.map(|v| r4(self.shown(v))))
                .collect(),
            lo: r4(self.shown(lo)),
            hi: r4(self.shown(hi)),
        })
    }

    /// The selection when it names a sensor. The page selects rooms; the
    /// desktop app selects devices, so `sel` may also be a sensor ID.
    fn sel_sensor(&self) -> Option<String> {
        let sel = self.sel.as_deref()?;
        self.input
            .sensors
            .sensors
            .iter()
            .find(|x| x.sensor == sel)
            .map(|s| s.sensor.clone())
    }

    /// The sensor whose readings the panel shows, and whose history its
    /// chart needs: the selected sensor, or the selected room's.
    pub fn panel_sensor(&self) -> Option<String> {
        if let Some(s) = self.sel_sensor() {
            return Some(s);
        }
        let room = self.room(self.sel.as_deref())?;
        self.input
            .sensors
            .sensors
            .iter()
            .find(|x| self.sensor_place(&x.sensor).room.as_deref() == Some(&room.id))
            .map(|s| s.sensor.clone())
    }

    fn panel(&self) -> (Option<Value>, Option<Chart>) {
        let by_sensor = self.sel_sensor();
        let room = match &by_sensor {
            Some(s) => self.room(self.sensor_place(s).room.as_deref()),
            None => self.room(self.sel.as_deref()),
        };
        if room.is_none() && by_sensor.is_none() {
            return (None, None);
        }
        let panel_sensor = self.panel_sensor();
        let s = self
            .input
            .sensors
            .sensors
            .iter()
            .find(|x| Some(&x.sensor) == panel_sensor.as_ref());
        let acs: Vec<String> = self
            .input
            .ac
            .iter()
            .flat_map(|a| &a.units)
            .filter(|a| {
                room.is_some_and(|room| {
                    self.ac_place(&a.name).and_then(|p| p.room).as_deref() == Some(&room.id)
                })
            })
            .map(|a| a.name.clone())
            .collect();
        let name = room.map_or_else(|| by_sensor.clone().unwrap_or_default(), |r| r.name.clone());
        let mut panel = serde_json::json!({ "room": room.map(|r| r.id.clone()), "name": name, "sensor": s.map(|s| s.sensor.clone()), "air_conditioners": acs });
        let Some(s) = s else {
            return (Some(panel), None);
        };
        let t = self.value_at(&s.sensor, "t");
        let h = self.value_at(&s.sensor, "h");
        let mut d = None;
        if let Some(tl) = &self.timeline
            && let Some((_, arr)) = tl.t.iter().find(|(k, _)| k == &s.sensor)
        {
            let i = self
                .idx
                .unwrap_or(tl.n.saturating_sub(1))
                .min(tl.n.saturating_sub(1)) as i64;
            let j = (i - js_round(3600.0 / tl.step) as i64).max(0) as usize;
            if let (Some(Some(past)), Some(t)) = (arr.get(j), t) {
                d = Some(self.degrees(t) - self.degrees(*past));
            }
        }
        let comfy = h.is_some_and(|h| (40.0..=60.0).contains(&h));
        let dew = match (t, h) {
            (Some(t), Some(h)) if h != 0.0 => {
                let g = (h / 100.0).ln() + (17.625 * t) / (243.04 + t);
                Some((243.04 * g) / (17.625 - g))
            }
            _ => None,
        };
        let r = s.reading.as_ref();
        let now = self.input.sensors.now;
        let rssi = r.and_then(|r| r.rssi);
        let o = panel.as_object_mut().unwrap();
        o.insert(
            "silent".into(),
            (r.is_none_or(|r| now - r.seen > STALE)).into(),
        );
        o.insert(
            "seen".into(),
            r.map_or("never heard".into(), |r| ago(now - r.seen)).into(),
        );
        o.insert(
            "temperature".into(),
            fmt(t.map(|t| self.degrees(t)), 1).into(),
        );
        o.insert(
            "humidity".into(),
            h.map_or("–".into(), |h| fmt(Some(h), 0) + "%").into(),
        );
        o.insert(
            "feel".into(),
            match h {
                None => "",
                Some(_) if comfy => "comfy",
                Some(h) if h < 40.0 => "dry",
                _ => "damp",
            }
            .into(),
        );
        o.insert(
            "delta".into(),
            d.map_or(Value::Null, |d| serde_json::json!({ "up": d >= 0.0, "text": fmt(Some(d.abs()), 1) + "° in the last hour" })),
        );
        o.insert(
            "battery".into(),
            r.and_then(|r| r.battery).map_or(Value::Null, Value::from),
        );
        let bars = match rssi {
            None => 0,
            Some(x) if x > -70.0 => 4,
            Some(x) if x > -78.0 => 3,
            Some(x) if x > -86.0 => 2,
            _ => 1,
        };
        o.insert("signal_bars".into(), bars.into());
        o.insert("rssi".into(), rssi.map_or(Value::Null, Value::from));
        o.insert("dew_point".into(), self.degrees_text(dew, 0).into());
        let ah = match (t, h) {
            (Some(t), Some(h)) => Some(abs_hum(t, h)),
            _ => None,
        };
        o.insert(
            "water".into(),
            ah.map_or("–".into(), |a| fmt(Some(a), 1) + " g/m³").into(),
        );
        o.insert(
            "co2".into(),
            self.value_at(&s.sensor, "c").map_or(
                Value::Null,
                |c| serde_json::json!({ "text": co2_text(c), "feel": co2_feel(c) }),
            ),
        );
        (Some(panel), self.input.history.as_ref().and_then(chart))
    }

    pub fn scene(&self) -> Scene {
        let vb = self.plan.view_box;
        let cols = self.input.view.heat_cols.unwrap_or(HEAT_COLS).max(1);
        let rows = (js_round((cols as f64 * vb[3]) / vb[2]) as usize).max(1);
        let placed = self.heat_sensors();
        let outside = self.outside(&placed);
        let acs = self.ac_heat();
        let mut cells = Vec::with_capacity(rows * cols);
        for j in 0..rows {
            for i in 0..cols {
                let p = [
                    vb[0] + ((i as f64 + 0.5) * vb[2]) / cols as f64,
                    vb[1] + ((j as f64 + 0.5) * vb[3]) / rows as f64,
                ];
                let cell = self.room_at(p).and_then(|room| {
                    let (v, alpha) = self.heat_at(p, room, &placed, outside.as_ref(), &acs)?;
                    Some(HeatCell {
                        room: room.id.clone(),
                        v: r4(self.shown(v)),
                        alpha,
                        color: css(color(v, &self.layer, alpha)),
                    })
                });
                cells.push(cell);
            }
        }
        let now = self.input.sensors.now;
        let pins = self
            .input
            .sensors
            .sensors
            .iter()
            .filter_map(|s| {
                let pl = self.sensor_place(&s.sensor);
                let at = pl.at?;
                let v = self.value_at(&s.sensor, &self.layer);
                let other = self.value_at(&s.sensor, if self.layer == "t" { "h" } else { "t" });
                let stale = s.reading.as_ref().is_none_or(|r| now - r.seen > STALE);
                let low = s.reading.as_ref().and_then(|r| r.battery) == Some(1.0);
                let t = self.layer == "t";
                Some(Pin {
                    sensor: s.sensor.clone(),
                    room: pl.room,
                    at: pt4(at),
                    text: match v {
                        None => "–".into(),
                        Some(v) if t => self.degrees_text(Some(v), 1),
                        Some(v) => fmt(Some(v), 0) + "%",
                    },
                    sub: match other {
                        None => s.sensor.clone(),
                        Some(o) if t => fmt(Some(o), 0) + "%",
                        Some(o) => self.degrees_text(Some(o), 1),
                    },
                    dot: v.map_or("#5b7089".into(), |v| css(color(v, &self.layer, 1.0))),
                    stale,
                    low_battery: low,
                    battery: s.reading.as_ref().and_then(|r| r.battery),
                    co2: self.value_at(&s.sensor, "c").map(co2_text),
                    title: format!(
                        "{} ({}){}{}",
                        self.sensor_name(&s.sensor),
                        s.sensor,
                        if stale { ", silent" } else { "" },
                        if low { ", battery low" } else { "" }
                    ),
                })
            })
            .collect();
        let past = !self.live();
        let air_conditioners = self
            .input
            .ac
            .iter()
            .flat_map(|a| &a.units)
            .filter_map(|a| {
                let pl = self.ac_place(&a.name)?;
                let on = !past && a.status.as_deref() == Some("ON");
                let mode = a.mode.clone().unwrap_or_default();
                Some(AcOut {
                    name: a.name.clone(),
                    room: pl.room,
                    at: pt4(pl.at),
                    angle: pl.angle,
                    on,
                    past,
                    cool: mode == "COOL",
                    title: format!(
                        "{} air conditioner: {}",
                        a.name,
                        if on {
                            format!(
                                "{} {}°",
                                mode.to_lowercase(),
                                a.temperature
                                    .map_or("undefined".into(), |t| js_num(self.degrees(t)))
                            )
                        } else {
                            "off".into()
                        }
                    ),
                })
            })
            .collect();
        let sc = scale(&self.layer);
        let (panel, chart) = self.panel();
        Scene {
            title: self
                .input
                .config
                .title
                .clone()
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "Thermometers".into()),
            status: if self.input.sensors.scanning {
                "Live"
            } else {
                "Not scanning"
            }
            .into(),
            layer: self.layer.clone(),
            auto: self.plan.auto,
            view_box: vb.map(r4),
            outline: self.plan.outline.iter().copied().map(pt4).collect(),
            rooms: self
                .plan
                .rooms
                .iter()
                .map(|r| RoomOut {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    points: r.points.iter().copied().map(pt4).collect(),
                    label: pt4(r.label),
                    label_angle: r.label_angle,
                    small: r.small,
                    outside: r.outside,
                    selected: Some(&r.id) == self.sel.as_ref(),
                    comfort: self.comfort(r),
                })
                .collect(),
            heat: Heat { cols, rows, cells },
            pins,
            air_conditioners,
            tips: self.home_tips(),
            outdoor: self.outdoor(),
            top: self.top_items(),
            legend: Legend {
                min: js_num(r4(self.shown(sc.min))) + sc.unit,
                max: js_num(r4(self.shown(sc.max))) + sc.unit,
                stops: sc
                    .stops
                    .iter()
                    .map(|&(v, c)| {
                        (
                            r4(((v - sc.min) / (sc.max - sc.min)) * 100.0),
                            c.to_string(),
                        )
                    })
                    .collect(),
            },
            timeline: self.spark(),
            panel,
            chart,
        }
    }
}

/// The longest gap that the line of an air monitor crosses, in seconds. What
/// it stores by itself is half an hour apart.
const JOIN: f64 = 2100.0;

/// Joins the readings of an air monitor for the line, as `bridge` on the page.
/// It is asked only every few minutes, so on a short range most slots between
/// two readings are empty. A gap longer than [`JOIN`] stays a gap.
fn bridge(line: &mut [Option<f64>], step: f64) {
    let mut last: Option<(usize, f64)> = None;
    for b in 0..line.len() {
        let Some(v) = line[b] else { continue };
        if let Some((a, from)) = last
            && (b - a) as f64 * step <= JOIN
        {
            for (k, slot) in line.iter_mut().enumerate().take(b).skip(a + 1) {
                *slot = Some(from + ((v - from) * (k - a) as f64) / (b - a) as f64);
            }
        }
        last = Some((b, v));
    }
}

/// A room chart's series from `/api/history`, as `chartView` on the page.
pub fn chart(data: &HistoryAnswer) -> Option<Chart> {
    let p = &data.points;
    if p.is_empty() {
        return None;
    }
    let n = (js_round((data.to - data.from) / data.step) as usize).max(2);
    let mut ta = vec![None; n];
    let mut ha = vec![None; n];
    let mut ts_ = vec![None; n];
    let mut hs_ = vec![None; n];
    let mut ca = vec![None; n];
    let smooth = data.smooth.len() == p.len();
    for (k, b) in p.iter().enumerate() {
        // The page writes a negative index as a property, outside the array.
        let i = ((b.ts - data.from) / data.step).floor().min((n - 1) as f64);
        if i >= 0.0 {
            let i = i as usize;
            ta[i] = Some(b.temperature);
            ha[i] = Some(b.humidity);
            let [t, h] = if smooth {
                data.smooth[k]
            } else {
                [b.temperature, b.humidity]
            };
            ts_[i] = Some(t);
            hs_[i] = Some(h);
            if b.co2.is_some() {
                ca[i] = b.co2;
            }
        }
    }
    let cs: Vec<f64> = p.iter().filter_map(|b| b.co2).collect();
    let mut cs_ = ca.clone();
    if !cs.is_empty() {
        for line in [&mut ts_, &mut hs_, &mut cs_] {
            bridge(line, data.step);
        }
    }
    let co2 = (!cs.is_empty()).then(|| {
        let lo = cs.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = cs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Co2Chart {
            values: ca.into_iter().map(|v| v.map(r4)).collect(),
            line: cs_.into_iter().map(|v| v.map(r4)).collect(),
            lo: r4(lo),
            hi: r4(hi),
            range: format!("CO₂ {}–{} ppm", fmt(Some(lo), 0), fmt(Some(hi), 0)),
        }
    });
    let min = |f: fn(&HistoryPoint) -> f64| p.iter().map(f).fold(f64::INFINITY, f64::min);
    let max = |f: fn(&HistoryPoint) -> f64| p.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let (lo, hi) = (min(|b| b.temperature_min), max(|b| b.temperature_max));
    let aa: Vec<Option<f64>> = ta
        .iter()
        .zip(&ha)
        .map(|(t, h)| Some(abs_hum((*t)?, (*h)?)))
        .collect();
    let ts: Vec<f64> = ta.iter().flatten().copied().collect();
    let t_mean = ts.iter().fold(0.0, |a, b| a + b) / ts.len() as f64;
    let ea: Vec<Option<f64>> = aa
        .iter()
        .map(|a| a.map(|a| (a / abs_hum(t_mean, 100.0)) * 100.0))
        .collect();
    let water_line: Vec<Option<f64>> = ts_
        .iter()
        .zip(&hs_)
        .map(|(t, h)| Some((abs_hum((*t)?, (*h)?) / abs_hum(t_mean, 100.0)) * 100.0))
        .collect();
    let real = |v: &[Option<f64>]| v.iter().flatten().copied().collect::<Vec<f64>>();
    let (as_, es) = (real(&aa), real(&ea));
    let hl = es.iter().copied().fold(min(|b| b.humidity), f64::min);
    let hh = es.iter().copied().fold(max(|b| b.humidity), f64::max);
    let water_range = if as_.is_empty() {
        String::new()
    } else {
        let a = as_.iter().copied().fold(f64::INFINITY, f64::min);
        let b = as_.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        format!("water {}–{} g/m³", fmt(Some(a), 1), fmt(Some(b), 1))
    };
    Some(Chart {
        n,
        from: r4(data.from),
        to: r4(data.to),
        temperature: ta.into_iter().map(|v| v.map(r4)).collect(),
        humidity: ha.into_iter().map(|v| v.map(r4)).collect(),
        water: ea.into_iter().map(|v| v.map(r4)).collect(),
        temperature_line: ts_.into_iter().map(|v| v.map(r4)).collect(),
        humidity_line: hs_.into_iter().map(|v| v.map(r4)).collect(),
        water_line: water_line.into_iter().map(|v| v.map(r4)).collect(),
        lo: r4(lo),
        hi: r4(hi),
        hl: r4(hl),
        hh: r4(hh),
        min: fmt(Some(lo), 1) + "° min",
        max: fmt(Some(hi), 1) + "° max",
        water_range,
        co2,
    })
}

/// [`chart`] with the water in grams and the extremes per slot.
pub fn chart_data(data: &HistoryAnswer) -> Option<ChartData> {
    let chart = chart(data)?;
    let mut low = vec![None; chart.n];
    let mut high = vec![None; chart.n];
    let mut grams = vec![None; chart.n];
    for b in &data.points {
        let i = ((b.ts - data.from) / data.step)
            .floor()
            .min((chart.n - 1) as f64);
        if i >= 0.0 {
            let i = i as usize;
            low[i] = Some(r4(b.temperature_min));
            high[i] = Some(r4(b.temperature_max));
            grams[i] = Some(r4(abs_hum(b.temperature, b.humidity)));
        }
    }
    Some(ChartData {
        chart,
        grams,
        low,
        high,
    })
}

/// Builds the scene for an input.
pub fn scene(input: &Input) -> Scene {
    Model::new(input).scene()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_fixed_follows_javascript() {
        assert_eq!(to_fixed(0.25, 1), "0.3"); // exact half: away from zero
        assert_eq!(to_fixed(0.15, 1), "0.1"); // 0.1499999...
        assert_eq!(to_fixed(-0.04, 1), "-0.0");
        assert_eq!(to_fixed(-0.0, 1), "0.0");
        assert_eq!(to_fixed(9.96, 1), "10.0");
        assert_eq!(to_fixed(21.6, 1), "21.6");
        assert_eq!(to_fixed(46.5, 0), "47");
        assert_eq!(to_fixed(2.5, 0), "3");
    }

    #[test]
    fn colors_match_the_scale() {
        assert_eq!(css(color(22.0, "t", 1.0)), "rgba(200,232,106,1)");
        assert_eq!(css(color(-5.0, "t", 0.3)), "rgba(90,63,176,0.3)");
        assert_eq!(css(color(23.0, "t", 1.0)), "rgba(228,221,98,1)");
    }

    #[test]
    fn fahrenheit() {
        let input = |fahrenheit, layer: &str| Input {
            sensors: serde_json::from_value(serde_json::json!({
                "now": 100.0,
                "sensors": [{ "sensor": "A1B2", "reading":
                    { "temperature": -5.0, "humidity": 50.0, "seen": 99.0 } }]
            }))
            .unwrap(),
            timeline: Some(
                serde_json::from_value(serde_json::json!({
                    "from": 0.0, "to": 7200.0, "step": 3600.0,
                    "sensors": { "A1B2": [
                        { "ts": 0, "temperature": -10.0, "humidity": 50.0 },
                        { "ts": 3600, "temperature": -5.0, "humidity": 50.0 }] }
                }))
                .unwrap(),
            ),
            view: ViewIn {
                fahrenheit,
                layer: Some(layer.into()),
                sel: Some("A1B2".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let (c, f) = (scene(&input(false, "t")), scene(&input(true, "t")));
        assert_eq!(
            (c.pins[0].text.as_str(), f.pins[0].text.as_str()),
            ("-5.0°", "23.0°")
        );
        // The scale moves along, so the colors stay.
        assert_eq!(c.pins[0].dot, f.pins[0].dot);
        assert_eq!(
            (f.legend.min.as_str(), f.legend.max.as_str()),
            ("32°", "82.4°")
        );
        let panel = f.panel.unwrap();
        assert_eq!(panel["temperature"], "23.0");
        // A difference has no offset: 5 °C are 9 °F.
        assert_eq!(panel["delta"]["text"], "9.0° in the last hour");
        let h = scene(&input(true, "h"));
        assert_eq!(
            (h.pins[0].text.as_str(), h.pins[0].sub.as_str()),
            ("50%", "23.0°")
        );
        assert_eq!(h.legend.max, "80%");
    }

    #[test]
    fn ago_texts() {
        assert_eq!(ago(10.0), "now");
        assert_eq!(ago(150.0), "3 min ago");
        assert_eq!(ago(7200.0), "2 h ago");
        assert_eq!(ago(400000.0), "5 d ago");
    }
}
