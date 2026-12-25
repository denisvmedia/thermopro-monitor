//! How each room feels and what to do about it, as the comfort part of
//! `web/index.html`: a badge on the plan, its card, and the tips of the
//! whole home. The outside air decides whether a window helps.

use serde::Serialize;

use super::{AcIn, JOIN, Model, Room, STALE, SensorIn, abs_hum, co2_feel, co2_text, fmt, inside};

/// How one room feels.
#[derive(Debug, Clone, Serialize)]
pub struct Comfort {
    /// "good", "fair", "poor", or "unknown" without a reading.
    pub level: &'static str,
    pub title: String,
    /// Temperature, humidity and CO₂, always in this order.
    pub factors: Vec<Factor>,
    /// What to do now, the most important first. None in the past.
    pub tips: Vec<Tip>,
    /// Which sensor is missing or silent.
    pub needs: Vec<Need>,
    /// Where the badge goes on the plan; none for a small room without a
    /// sensor.
    pub at: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Factor {
    /// "t", "h" or "c", as the layers.
    pub kind: &'static str,
    pub icon: &'static str,
    pub name: &'static str,
    /// "ok", "warn", "bad", or "none" without a value.
    pub state: &'static str,
    pub value: String,
    pub feel: &'static str,
    /// Where the value and the fine range are on the bar, in percent.
    pub mark: Option<f64>,
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Tip {
    pub act: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    /// Empty in the home's list when the tip is for several rooms.
    pub text: String,
    pub urgent: bool,
    /// About heat, for the color.
    pub warm: bool,
    /// Only in the home's list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Need {
    pub kind: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    /// Only in the home's list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<Vec<String>>,
}

/// The tips of all rooms, the same ones together, and what the home lacks.
#[derive(Debug, Clone, Default, Serialize)]
pub struct HomeTips {
    pub tips: Vec<Tip>,
    pub needs: Vec<Need>,
}

/// The averages of some sensors.
#[derive(Debug, Clone, Copy, Default)]
pub struct Air {
    pub t: Option<f64>,
    pub h: Option<f64>,
    pub c: Option<f64>,
}

/// The usual limits for a home: 20 to 25 degrees and 40 to 60% are fine;
/// past the outer pair it is bad.
const TEMPERATURE: [f64; 4] = [18.0, 20.0, 25.0, 27.0];
const HUMIDITY: [f64; 4] = [30.0, 40.0, 60.0, 70.0];

fn factor(kind: &'static str, v: Option<f64>, measured: bool, degrees: String) -> Factor {
    let (icon, name, [lo, hi, from, to]) = match kind {
        "t" => ("i-therm", "Temperature", [14.0, 31.0, 20.0, 25.0]),
        "h" => ("i-drop", "Humidity", [10.0, 90.0, 40.0, 60.0]),
        _ => ("i-co2", "CO₂", [400.0, 2600.0, 400.0, 1000.0]),
    };
    let at = |x: f64| (((x - lo) / (hi - lo)) * 100.0).clamp(0.0, 100.0);
    let step = |v: f64, [a, b, c, d]: [f64; 4]| match v {
        v if v < a => 0,
        v if v < b => 1,
        v if v <= c => 2,
        v if v <= d => 3,
        _ => 4,
    };
    let states = ["bad", "warn", "ok", "warn", "bad"];
    let (state, value, feel) = match (kind, v) {
        (_, None) => (
            "none",
            "–".into(),
            if measured { "no data" } else { "no sensor" },
        ),
        ("t", Some(v)) => {
            let i = step(v, TEMPERATURE);
            (
                states[i],
                degrees,
                ["cold", "cool", "comfy", "warm", "hot"][i],
            )
        }
        ("h", Some(v)) => {
            let i = step(v, HUMIDITY);
            (
                states[i],
                fmt(Some(v), 0) + "%",
                ["very dry", "dry", "comfy", "damp", "very damp"][i],
            )
        }
        (_, Some(v)) => {
            let feel = co2_feel(v);
            let state = match feel {
                "fresh" => "ok",
                "stuffy" => "warn",
                _ => "bad",
            };
            (state, co2_text(v), feel)
        }
    };
    Factor {
        kind,
        icon,
        name,
        state,
        value,
        feel,
        mark: v.map(|v| super::r4(at(v))),
        from: super::r4(at(from)),
        to: super::r4(at(to)),
    }
}

/// The icon and the title of an action, and whether it is about heat.
fn act(name: &'static str) -> (&'static str, &'static str, bool) {
    match name {
        "air" => ("i-window", "Open a window", false),
        "heat" => ("i-flame", "Turn the heating up", true),
        "cooler" => ("i-cooler", "Turn the heating down", true),
        "cool" => ("i-snow", "Turn on the air conditioner", false),
        "acoff" => ("i-power", "Turn off the air conditioner", true),
        "shade" => ("i-shade", "Keep the heat out", true),
        "humidify" => ("i-mist", "Use a humidifier", false),
        "acdry" => ("i-dry", "Set the air conditioner to dry", false),
        _ => ("i-dry", "Use a dehumidifier", false),
    }
}

/// Adds a tip; two reasons for the same action make one tip.
fn add(tips: &mut Vec<Tip>, name: &'static str, text: String, urgent: bool) {
    if let Some(had) = tips.iter_mut().find(|t| t.act == name) {
        had.text = format!("{} {text}", had.text);
        had.urgent |= urgent;
        return;
    }
    let (icon, title, warm) = act(name);
    tips.push(Tip {
        act: name,
        icon,
        title,
        text,
        urgent,
        warm,
        rooms: None,
    });
}

/// What to do in a room with this air, with the outside air and the room's
/// air conditioners. `deg` writes a temperature on the person's scale.
fn tips_for(air: Air, out: Air, acs: &[&AcIn], deg: impl Fn(f64, usize) -> String) -> Vec<Tip> {
    let mut tips = Vec::new();
    let on = |modes: &[&str]| {
        acs.iter().any(|a| {
            a.status.as_deref() == Some("ON")
                && a.mode.as_deref().is_some_and(|m| modes.contains(&m))
        })
    };
    let o = out.t.map(|t| deg(t, 0) + " outside").unwrap_or_default();
    if let Some(c) = air.c.filter(|&c| c >= 1000.0) {
        let how = match out.t {
            None => "10 minutes are enough.".into(),
            Some(ot) if ot < 5.0 => {
                format!("It is {o}: 5 minutes wide open are enough, and the walls stay warm.")
            }
            Some(ot) if air.t.is_some_and(|t| ot > t + 2.0) => {
                format!("It is {o}: 5 minutes, then close it.")
            }
            _ => format!("It is {o}: 10 to 15 minutes are enough."),
        };
        let text = format!("CO₂ is {}. {how}", co2_text(c));
        add(&mut tips, "air", text, c > 2000.0);
    }
    if let Some(t) = air.t.filter(|&t| t > 25.0 && !on(&["COOL", "AUTO"])) {
        let hot = t > 27.0;
        if on(&["HEAT"]) {
            add(
                &mut tips,
                "acoff",
                "It is heating a warm room.".into(),
                false,
            );
        } else if out.t.is_some_and(|ot| ot < 15.0) {
            let text = format!(
                "It is {} here and {o}. If it is off already, open a window for a while.",
                deg(t, 1)
            );
            add(&mut tips, "cooler", text, hot);
        } else if out.t.is_some_and(|ot| ot <= t - 2.0) {
            let text = format!("It is {o}, so the room cools down by itself.");
            add(&mut tips, "air", text, hot);
        } else if !acs.is_empty() {
            let text = match out.t {
                None => format!("It is {} here.", deg(t, 1)),
                Some(_) => format!("It is {o}, so a window does not help."),
            };
            add(&mut tips, "cool", text, hot);
        } else {
            let text = "Keep the windows and the blinds closed until the evening.";
            let text = match out.t {
                None => text.into(),
                Some(_) => format!("It is {o}. {text}"),
            };
            add(&mut tips, "shade", text, hot);
        }
    }
    if let Some(t) = air.t.filter(|&t| t < 20.0 && !on(&["HEAT", "AUTO"])) {
        if on(&["COOL"]) {
            add(
                &mut tips,
                "acoff",
                "It is cooling a cool room.".into(),
                false,
            );
        } else if let Some(ot) = out.t.filter(|&ot| ot >= t + 2.0) {
            let text = format!("It is warmer outside: {}.", deg(ot, 0));
            add(&mut tips, "air", text, false);
        } else {
            let more = if acs.is_empty() {
                ""
            } else {
                " The air conditioner can help."
            };
            let text = format!("It is {} here.{more}", deg(t, 1));
            add(&mut tips, "heat", text, t < 18.0);
        }
    }
    // Air from outside keeps its water when it warms up, so its humidity in
    // here is lower. A cold room is not aired for that: it has to warm up
    // first.
    let water = out.t.zip(out.h).map(|(t, h)| abs_hum(t, h));
    let here = air.t.zip(air.h).map(|(t, h)| abs_hum(t, h));
    let warmed = water
        .zip(air.t)
        .map(|(w, t)| ((w / abs_hum(t.max(20.0), 100.0)) * 100.0).min(100.0));
    if let Some(h) = air.h.filter(|&h| h < 40.0) {
        let warm = air
            .t
            .is_some_and(|t| t >= 20.0 || out.t.is_some_and(|ot| ot >= t));
        match warmed {
            Some(w) if w >= 40.0 && w >= h + 5.0 && warm => {
                let text = format!(
                    "The outside air is more humid: {}% at the room's temperature.",
                    fmt(Some(w), 0)
                );
                add(&mut tips, "air", text, false);
            }
            _ => {
                let text = match warmed {
                    Some(w) if w < 40.0 => format!(
                        "Airing does not help: the outside air has only {}% once it warms up here.",
                        fmt(Some(w), 0)
                    ),
                    _ => "40 to 60% is best for the skin, the throat and wood.".into(),
                };
                add(&mut tips, "humidify", text, h < 30.0);
            }
        }
    }
    if let Some(h) = air.h.filter(|&h| h > 60.0 && !on(&["DRY"])) {
        match water.zip(here) {
            Some((w, here)) if w <= here - 1.0 => {
                let text = format!(
                    "The outside air is drier: {} g/m³ of water, {} here.",
                    fmt(Some(w), 1),
                    fmt(Some(here), 1)
                );
                add(&mut tips, "air", text, h > 70.0);
            }
            _ => {
                let dries = !acs.is_empty() && air.t.is_some_and(|t| t >= 20.0);
                let why = if water.is_none() {
                    ""
                } else {
                    "The outside air is no drier, so keep the window closed. "
                };
                add(
                    &mut tips,
                    if dries { "acdry" } else { "dry" },
                    format!("{why}Damp air brings mold."),
                    h > 70.0,
                );
            }
        }
    }
    tips
}

fn need(kind: &'static str) -> Need {
    let (icon, title, text) = match kind {
        "thermometer" => (
            "i-therm",
            "Add a thermometer",
            "No sensor here, so the color on the plan is a guess. A ThermoPro Bluetooth thermometer shows temperature and humidity.",
        ),
        "co2" => (
            "i-co2",
            "Add an air monitor",
            "CO₂ is not measured here. A Temtop C1+ shows when it is time to open a window.",
        ),
        "outside" => (
            "i-cloud",
            "Add an outside thermometer",
            "On a balcony or outside a window. The tips then know when a window helps.",
        ),
        _ => (
            "i-bat",
            "Check the sensor",
            "Nothing was heard from one here for a while. Look at its battery and its distance.",
        ),
    };
    Need {
        kind,
        icon,
        title,
        text,
        rooms: None,
    }
}

impl Model<'_> {
    fn sensors_in(&self, room: &str) -> Vec<&SensorIn> {
        let all = self.input.sensors.sensors.iter();
        all.filter(|s| self.sensor_place(&s.sensor).room.as_deref() == Some(room))
            .collect()
    }

    /// An air monitor is asked only every few minutes, so it may be quiet
    /// longer than a thermometer.
    fn quiet(&self, s: &SensorIn) -> bool {
        s.reading.as_ref().is_none_or(|r| {
            self.input.sensors.now - r.seen > if r.co2.is_some() { JOIN } else { STALE }
        })
    }

    pub(super) fn air_of(&self, sensors: &[&SensorIn]) -> Air {
        let live = self.live();
        let mean = |layer: &str| {
            let v: Vec<f64> = sensors
                .iter()
                .filter(|s| !live || !self.quiet(s))
                .filter_map(|s| self.value_at(&s.sensor, layer))
                .collect();
            (!v.is_empty()).then(|| v.iter().fold(0.0, |a, b| a + b) / v.len() as f64)
        };
        Air {
            t: mean("t"),
            h: mean("h"),
            c: mean("c"),
        }
    }

    pub(super) fn outside_sensors(&self) -> Vec<&SensorIn> {
        let all = self.input.sensors.sensors.iter();
        all.filter(|s| self.is_outside(self.sensor_place(&s.sensor).room.as_deref()))
            .collect()
    }

    /// Without a plan nothing tells which sensor is outside, so no room is
    /// rated.
    pub(super) fn comfort(&self, room: &Room) -> Option<Comfort> {
        if room.outside || self.plan.auto {
            return None;
        }
        let sensors = self.sensors_in(&room.id);
        let (air, live) = (self.air_of(&sensors), self.live());
        let monitor = sensors
            .iter()
            .any(|s| s.reading.as_ref().is_some_and(|r| r.co2.is_some()));
        let factors = vec![
            factor("t", air.t, !sensors.is_empty(), self.degrees_text(air.t, 1)),
            factor("h", air.h, !sensors.is_empty(), String::new()),
            factor("c", air.c, monitor, String::new()),
        ];
        let known = factors.iter().any(|f| f.state != "none");
        let off: Vec<&Factor> = factors
            .iter()
            .filter(|f| f.state != "none" && f.state != "ok")
            .collect();
        let level = if !known {
            "unknown"
        } else if off.iter().any(|f| f.state == "bad") {
            "poor"
        } else if !off.is_empty() {
            "fair"
        } else {
            "good"
        };
        let mut needs = Vec::new();
        if sensors.is_empty() {
            needs.push(need("thermometer"));
        } else if live {
            if sensors.iter().any(|s| self.quiet(s)) {
                needs.push(need("silent"));
            }
            if !monitor {
                needs.push(need("co2"));
            }
        }
        let title = match level {
            "unknown" if sensors.is_empty() => "No sensor".into(),
            "unknown" => "No fresh readings".into(),
            "good" => "Comfortable".into(),
            _ => {
                let words = off
                    .iter()
                    .map(|f| if f.feel == "bad" { "bad air" } else { f.feel })
                    .collect::<Vec<_>>()
                    .join(", ");
                words[..1].to_uppercase() + &words[1..]
            }
        };
        let acs: Vec<&AcIn> = self
            .input
            .ac
            .iter()
            .filter(|a| a.enabled && a.connected)
            .flat_map(|a| &a.units)
            .filter(|a| self.ac_place(&a.name).and_then(|p| p.room).as_deref() == Some(&room.id))
            .collect();
        let tips = if live {
            let out = self.air_of(&self.outside_sensors());
            tips_for(air, out, &acs, |t, digits| {
                self.degrees_text(Some(t), digits)
            })
        } else {
            Vec::new()
        };
        let at = self.comfort_at(room, !sensors.is_empty(), !tips.is_empty());
        Some(Comfort {
            level,
            title,
            factors,
            tips,
            needs,
            at: at.map(super::pt4),
        })
    }

    /// A free place for the badge next to the room's name: above it, under
    /// it, or on a side, inside the walls and off the devices. A small room
    /// without a sensor gets none.
    fn comfort_at(&self, room: &Room, sensed: bool, wide: bool) -> Option<[f64; 2]> {
        if !sensed && room.small {
            return None;
        }
        let vb = self.plan.view_box;
        let u = ((vb[2] * vb[3]) / (440.0 * 528.0)).sqrt();
        let a = (room.label_angle * std::f64::consts::PI) / 180.0;
        let w = if wide { 18.0 } else { 11.0 };
        // The length as JavaScript counts it.
        let half = room.name.encode_utf16().count() as f64 * if room.small { 1.9 } else { 2.4 };
        let pins = self
            .input
            .sensors
            .sensors
            .iter()
            .filter_map(|s| Some((self.sensor_place(&s.sensor).at?, 28.0)));
        let units = self
            .input
            .ac
            .iter()
            .flat_map(|x| &x.units)
            .filter_map(|x| Some((self.ac_place(&x.name)?.at, 14.0)));
        let busy: Vec<([f64; 2], f64)> = pins.chain(units).collect();
        let spots = [
            [0.0, -20.0],
            [0.0, 14.0],
            [half + w + 4.0, -3.0],
            [-half - w - 4.0, -3.0],
            [0.0, -32.0],
            [0.0, 26.0],
            [0.0, 50.0],
            [0.0, 64.0],
        ]
        .map(|[x, y]| {
            [
                room.label[0] + (x * a.cos() - y * a.sin()) * u,
                room.label[1] + (x * a.sin() + y * a.cos()) * u,
            ]
        });
        let fits = |[x, y]: [f64; 2]| {
            [[-w, -11.0], [w, -11.0], [w, 11.0], [-w, 11.0]]
                .iter()
                .all(|[dx, dy]| inside([x + dx * u, y + dy * u], &room.points))
                && !busy.iter().any(|(p, half)| {
                    (p[0] - x).abs() < (half + w) * u && (p[1] - y).abs() < (14.0 + 11.0) * u
                })
        };
        Some(spots.into_iter().find(|&s| fits(s)).unwrap_or(spots[0]))
    }

    /// The tips for the whole home. A tip for several rooms has no text: the
    /// numbers are in the rooms' cards.
    pub(super) fn home_tips(&self) -> HomeTips {
        let mut home = HomeTips::default();
        if !self.live() || self.plan.auto {
            return home;
        }
        let mut bare = Vec::new();
        for room in &self.plan.rooms {
            let Some(comfort) = self.comfort(room) else {
                continue;
            };
            for tip in comfort.tips {
                match home.tips.iter_mut().find(|t| t.act == tip.act) {
                    Some(had) => {
                        had.rooms.get_or_insert_default().push(room.name.clone());
                        had.text.clear();
                        had.urgent |= tip.urgent;
                    }
                    None => home.tips.push(Tip {
                        rooms: Some(vec![room.name.clone()]),
                        ..tip
                    }),
                }
            }
            if !room.small && comfort.needs.iter().any(|n| n.kind == "thermometer") {
                bare.push(room.name.clone());
            }
        }
        home.tips.sort_by_key(|t| !t.urgent);
        let silent: Vec<String> = self
            .plan
            .rooms
            .iter()
            .filter(|r| self.sensors_in(&r.id).iter().any(|s| self.quiet(s)))
            .map(|r| r.name.clone())
            .collect();
        let mut push = |kind, rooms| {
            home.needs.push(Need {
                rooms: Some(rooms),
                ..need(kind)
            })
        };
        if !silent.is_empty() {
            push("silent", silent);
        }
        if self.outside_sensors().is_empty() {
            push("outside", vec![]);
        }
        let monitors = self.input.sensors.sensors.iter();
        if !monitors
            .filter_map(|s| s.reading.as_ref())
            .any(|r| r.co2.is_some())
        {
            push("co2", vec![]);
        }
        if !bare.is_empty() {
            push("thermometer", bare);
        }
        home
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Input, ViewIn, scene};
    use super::*;

    /// The actions for a room's `[t, h, co2]` with `[t, h]` outside, with
    /// "!" for the urgent ones.
    fn acts(air: [Option<f64>; 3], out: [Option<f64>; 2], ac: Option<(&str, &str)>) -> String {
        let unit = ac.map(|(status, mode)| AcIn {
            status: Some(status.into()),
            mode: Some(mode.into()),
            ..Default::default()
        });
        let units: Vec<&AcIn> = unit.iter().collect();
        let [t, h, c] = air;
        let out = Air {
            t: out[0],
            h: out[1],
            c: None,
        };
        tips_for(Air { t, h, c }, out, &units, |t, d| fmt(Some(t), d) + "°")
            .iter()
            .map(|t| format!("{}{}", t.act, if t.urgent { "!" } else { "" }))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn texts_use_the_chosen_degrees() {
        let input = |fahrenheit| {
            Input {
            config: serde_json::from_value(serde_json::json!({
                "plan": { "view_box": [0, 0, 440, 528], "rooms": [
                    { "id": "kids", "name": "Kids", "points": [[0, 0], [440, 0], [440, 300], [0, 300]] }] },
                "sensors": { "A1B2": { "room": "kids", "x": 220, "y": 220 } }
            }))
            .unwrap(),
            sensors: serde_json::from_value(serde_json::json!({
                "now": 100.0,
                "sensors": [{ "sensor": "A1B2", "reading":
                    { "temperature": 17.5, "humidity": 50.0, "seen": 99.0 } }]
            }))
            .unwrap(),
            view: ViewIn {
                fahrenheit,
                ..Default::default()
            },
            ..Default::default()
        }
        };
        let kids = |fahrenheit| scene(&input(fahrenheit)).rooms.remove(0).comfort.unwrap();
        let (c, f) = (kids(false), kids(true));
        assert_eq!(c.tips[0].text, "It is 17.5° here.");
        assert_eq!(f.tips[0].text, "It is 63.5° here.");
        assert_eq!(
            (c.factors[0].value.as_str(), f.factors[0].value.as_str()),
            ("17.5°", "63.5°")
        );
        // The limits and the bar do not move.
        assert_eq!((c.level, c.factors[0].mark), (f.level, f.factors[0].mark));
    }

    #[test]
    fn tips_follow_the_outside_air() {
        let room = |t, h| [Some(t), Some(h), None];
        let stuffy = |t, h, c| [Some(t), Some(h), Some(c)];
        let out = |t, h| [Some(t), Some(h)];
        let (none, off) = (None, Some(("OFF", "COOL")));
        for (air, outside, ac, want) in [
            (stuffy(22.0, 50.0, 600.0), out(8.0, 80.0), none, ""),
            (stuffy(22.0, 45.0, 1300.0), out(-5.0, 80.0), none, "air"),
            (stuffy(24.0, 50.0, 2300.0), out(33.0, 40.0), none, "air!"),
            // Dry: a window helps only with humid air outside.
            (room(21.5, 36.0), out(8.5, 78.0), none, "humidify"),
            (room(22.0, 25.0), out(-10.0, 80.0), none, "humidify!"),
            (room(22.0, 34.0), out(17.0, 90.0), none, "air"),
            // Cold and dry: no window while it is colder outside.
            (room(18.6, 33.0), out(8.5, 90.0), none, "heat humidify"),
            (room(16.0, 50.0), out(2.0, 80.0), off, "heat!"),
            (room(17.0, 50.0), out(22.0, 45.0), none, "air"),
            (room(18.0, 50.0), out(2.0, 80.0), Some(("ON", "HEAT")), ""),
            (
                room(18.5, 50.0),
                out(28.0, 50.0),
                Some(("ON", "COOL")),
                "acoff",
            ),
            // Warm: the heating in winter, a window on a cool evening, the
            // air conditioner on a hot day.
            (room(26.0, 45.0), out(8.0, 80.0), off, "cooler"),
            (
                room(26.0, 45.0),
                out(8.0, 80.0),
                Some(("ON", "HEAT")),
                "acoff",
            ),
            (room(28.0, 45.0), out(19.0, 60.0), off, "air!"),
            (room(28.0, 45.0), out(33.0, 40.0), off, "cool!"),
            (room(28.0, 45.0), out(33.0, 40.0), Some(("ON", "AUTO")), ""),
            (room(28.0, 45.0), out(33.0, 40.0), none, "shade!"),
            (room(28.0, 45.0), [None, None], off, "cool!"),
            // Damp: a window only when the outside air has less water.
            (room(21.0, 68.0), out(5.0, 80.0), none, "air"),
            (room(24.0, 72.0), out(24.0, 85.0), off, "acdry!"),
            (room(24.0, 72.0), out(24.0, 85.0), Some(("ON", "DRY")), ""),
            (room(24.0, 72.0), out(24.0, 85.0), none, "dry!"),
            (stuffy(21.0, 66.0, 1200.0), out(5.0, 80.0), none, "air"),
            ([None, None, None], out(8.0, 80.0), none, ""),
        ] {
            assert_eq!(acts(air, outside, ac), want, "{air:?}, {outside:?}, {ac:?}");
        }
    }
}
