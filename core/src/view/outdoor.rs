//! How it is outside and what to wear, from the forecast of the person's
//! weather service and the sensors outside. The page gets this ready made
//! from the server, so these rules are only here.

use serde::Serialize;

use super::{Factor, Input, Model, Tip, fmt, r4};
use crate::clothes::{self, Moment};
use crate::weather::{Credit, Hour, WeatherAnswer};

/// How it is outside now.
#[derive(Debug, Clone, Serialize)]
pub struct Outdoor {
    /// "good", "fair", "poor", or "unknown" without a forecast.
    pub level: &'static str,
    pub title: String,
    /// The temperature, for the tile of a home without a sensor outside.
    pub value: String,
    /// What it feels like, wind, rain and sun, always in this order.
    pub factors: Vec<Factor>,
    pub wear: Vec<Tip>,
    /// The picture of a girl and a boy dressed like this, see
    /// [`clothes::figure`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figure: Option<String>,
    /// Where the temperature is from, or why there is no forecast.
    pub note: String,
    pub credit: Option<Credit>,
}

/// A closed balcony or one in the sun is warmer than the street. A sensor
/// that is further from the forecast than this does not count.
const NEAR: f64 = 3.0;
/// A forecast entry covers at most six hours.
const LONGEST: f64 = 6.0 * 3600.0;

/// What the person's scale changes, in [`Model`]'s terms.
struct Scale<'a>(&'a Model<'a>);

impl Scale<'_> {
    fn deg(&self, celsius: f64) -> String {
        self.0.degrees_text(Some(celsius), 0)
    }

    fn speed(&self, meters: f64) -> String {
        if self.0.input.view.fahrenheit {
            fmt(Some(meters * 2.236_94), 0) + " mph"
        } else {
            fmt(Some(meters * 3.6), 0) + " km/h"
        }
    }

    fn rain(&self, millimeters: f64) -> String {
        if self.0.input.view.fahrenheit {
            fmt(Some(millimeters / 25.4), 2) + " in/h"
        } else {
            fmt(Some(millimeters), 1) + " mm/h"
        }
    }
}

impl Model<'_> {
    /// None in the past and without a weather service.
    pub(super) fn outdoor(&self) -> Option<Outdoor> {
        let weather = self.input.weather.as_ref().filter(|w| w.enabled)?;
        if !self.live() {
            return None;
        }
        Some(self.outdoor_now(weather).unwrap_or_else(|| {
            Outdoor {
                level: "unknown",
                title: "No forecast".into(),
                value: "–".into(),
                factors: Vec::new(),
                wear: Vec::new(),
                figure: None,
                note: weather
                    .error
                    .clone()
                    .unwrap_or_else(|| "The weather service has not answered yet.".into()),
                credit: None,
            }
        }))
    }

    fn outdoor_now(&self, weather: &WeatherAnswer) -> Option<Outdoor> {
        let forecast = weather.forecast.as_ref()?;
        let now = self.input.sensors.now;
        let first = forecast.hours.iter().rposition(|h| h.time <= now)?;
        let hours = &forecast.hours[first..];
        if now - hours[0].time > LONGEST {
            return None;
        }
        let mut moments: Vec<Moment> = hours.iter().map(|h| moment(h, now)).collect();
        // The own sensors know better, unless they are not really outside.
        let own = self.air_of(&self.outside_sensors());
        let scale = Scale(self);
        let there = moments[0].temperature;
        let mut note = "The temperature is from the forecast.".to_string();
        if let Some(t) = own.t {
            if (t - there).abs() <= NEAR {
                moments[0].temperature = t;
                moments[0].humidity = own.h.or(moments[0].humidity);
                note = "The temperature is from your sensor outside, the rest from the forecast."
                    .into();
            } else {
                note = format!(
                    "Your sensor outside shows {}, the forecast {}. This uses the forecast: a closed balcony or the sun makes a difference.",
                    scale.deg(t),
                    scale.deg(there)
                );
            }
        }
        let factors = factors(&moments[0], &scale);
        let off = |state: &str| factors.iter().any(|f| f.state == state);
        let level = match () {
            _ if off("bad") => "poor",
            _ if off("warn") => "fair",
            _ => "good",
        };
        let mut words: Vec<&str> = vec![factors[0].feel];
        let rest = factors[1..].iter().filter(|f| f.state != "ok");
        words.extend(rest.map(|f| f.feel));
        let text = words.join(", ");
        let title = text[..1].to_uppercase() + &text[1..];
        let wear = clothes::wear(&moments, |t| scale.deg(t), |v| scale.speed(v));
        Some(Outdoor {
            level,
            title,
            value: self.degrees_text(Some(moments[0].temperature), 1),
            factors,
            figure: clothes::figure(&wear),
            wear: wear
                .into_iter()
                .map(|w| Tip {
                    act: w.what,
                    icon: w.icon,
                    title: w.title,
                    text: w.text,
                    urgent: w.urgent,
                    warm: w.warm,
                    rooms: None,
                })
                .collect(),
            note,
            credit: Some(forecast.credit.clone()),
        })
    }
}

fn moment(h: &Hour, now: f64) -> Moment {
    Moment {
        ahead: ((h.time - now) / 3600.0).max(0.0),
        temperature: h.temperature,
        humidity: h.humidity,
        wind: h.wind,
        gust: h.gust.unwrap_or(h.wind),
        rain: h.rain,
        rain_chance: h.rain_chance,
        thunder: h.thunder.unwrap_or(0.0),
        uv: h.uv.unwrap_or(0.0),
        snow: h.snow,
    }
}

/// The first step whose limit the value stays under.
fn step(v: f64, limits: &[f64]) -> usize {
    limits.iter().take_while(|&&limit| v >= limit).count()
}

fn factors(now: &Moment, scale: &Scale) -> Vec<Factor> {
    let feels = now.feels();
    let sky = |kind, icon, name, (state, feel), value, v: f64, [lo, hi, from, to]: [f64; 4]| {
        let at = |x: f64| r4((((x - lo) / (hi - lo)) * 100.0).clamp(0.0, 100.0));
        Factor {
            kind,
            icon,
            name,
            state,
            value,
            feel,
            mark: Some(at(v)),
            from: at(from),
            to: at(to),
        }
    };
    let warm = [
        ("bad", "freezing"),
        ("warn", "cold"),
        ("ok", "cool"),
        ("ok", "pleasant"),
        ("warn", "warm"),
        ("bad", "hot"),
    ][step(feels, &[-10.0, 5.0, 14.0, 27.0, 34.0])];
    let wind = [
        ("ok", "calm"),
        ("ok", "a breeze"),
        ("warn", "windy"),
        ("bad", "stormy"),
    ][step(now.gust, &[4.0, 10.0, 17.0])];
    let wet = if now.snow {
        [("ok", "dry"), ("warn", "snow"), ("bad", "heavy snow")]
    } else {
        [("ok", "dry"), ("warn", "rain"), ("bad", "heavy rain")]
    }[step(now.rain, &[0.2, 4.0])];
    let sun = [
        ("ok", "low"),
        ("warn", "strong sun"),
        ("bad", "very strong sun"),
    ][step(now.uv, &[2.95, 7.5])];
    vec![
        sky(
            "feels",
            "i-therm",
            "Feels like",
            warm,
            scale.deg(feels),
            feels,
            [-20.0, 40.0, 5.0, 27.0],
        ),
        sky(
            "wind",
            "i-wind",
            "Gusts",
            wind,
            scale.speed(now.gust),
            now.gust,
            [0.0, 25.0, 0.0, 10.0],
        ),
        sky(
            "rain",
            "i-umbrella",
            if now.snow { "Snow" } else { "Rain" },
            wet,
            scale.rain(now.rain),
            now.rain,
            [0.0, 8.0, 0.0, 0.2],
        ),
        sky(
            "sun",
            "i-sun",
            "UV index",
            sun,
            fmt(Some(now.uv), 0),
            now.uv,
            [0.0, 11.0, 0.0, 3.0],
        ),
    ]
}

/// What the page gets from the server: the forecast for the apps, which
/// have their own scale, and the finished card for the page itself.
#[derive(Debug, Clone, Default, Serialize)]
pub struct OutdoorAnswer {
    #[serde(flatten)]
    pub weather: WeatherAnswer,
    pub outdoor: Option<Outdoor>,
}

/// The answer for these inputs, which have the forecast in them.
pub fn outdoor(input: &Input) -> OutdoorAnswer {
    OutdoorAnswer {
        weather: input.weather.clone().unwrap_or_default(),
        outdoor: Model::new(input).outdoor(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(own: Option<f64>, fahrenheit: bool) -> Input {
        let hour = |h: usize, t: f64, rain: f64| {
            serde_json::json!({ "time": h * 3600, "temperature": t,
            "humidity": 80.0, "wind": 3.0, "gust": 12.0, "rain": rain })
        };
        let hours: Vec<_> = (0..24)
            .map(|h| hour(h, 4.0, if h == 5 { 1.0 } else { 0.0 }))
            .collect();
        Input {
            config: serde_json::from_value(serde_json::json!({
                "plan": { "view_box": [0, 0, 440, 528], "rooms": [
                    { "id": "balcony", "name": "Balcony", "outside": true,
                      "points": [[0, 0], [440, 0], [440, 300], [0, 300]] }] },
                "sensors": { "A1B2": { "room": "balcony", "x": 220, "y": 220 } }
            }))
            .unwrap(),
            sensors: serde_json::from_value(serde_json::json!({
                "now": 7300.0,
                "sensors": [{ "sensor": "A1B2", "reading": own.map(|t| serde_json::json!(
                    { "temperature": t, "humidity": 70.0, "seen": 7290.0 })) }]
            }))
            .unwrap(),
            weather: Some(
                serde_json::from_value(serde_json::json!({ "enabled": true, "forecast": {
                    "credit": { "text": "Data by A", "link": "", "license": "", "license_link": "" },
                    "hours": hours } }))
                .unwrap(),
            ),
            view: super::super::ViewIn {
                fahrenheit,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn a_near_sensor_counts_and_a_far_one_does_not() {
        let near = outdoor(&input(Some(5.5), false)).outdoor.unwrap();
        assert_eq!((near.level, near.value.as_str()), ("fair", "5.5°"));
        assert_eq!(near.title, "Cold, windy");
        assert!(near.note.contains("from your sensor outside"));
        let far = outdoor(&input(Some(12.0), false)).outdoor.unwrap();
        assert_eq!(far.value, "4.0°");
        assert!(
            far.note
                .starts_with("Your sensor outside shows 12°, the forecast 4°.")
        );
        let none = outdoor(&input(None, false)).outdoor.unwrap();
        assert_eq!(none.note, "The temperature is from the forecast.");
        // Rain at five, and it is two now.
        assert_eq!(near.wear[1].title, "A raincoat".to_string());
        assert!(near.wear[1].text.starts_with("Rain in about 3 hours"));
        assert_eq!(near.figure.as_deref(), Some("cold"));
    }

    #[test]
    fn the_scale_is_the_persons() {
        let f = outdoor(&input(Some(5.0), true)).outdoor.unwrap();
        assert_eq!(f.value, "41.0°");
        assert_eq!(f.factors[1].value, "27 mph");
        assert_eq!(f.factors[2].value, "0.00 in/h");
        assert!(f.wear[1].text.contains("27 mph"));
    }

    #[test]
    fn without_a_forecast_it_says_why_and_without_a_service_nothing() {
        let mut i = input(None, false);
        i.weather = Some(WeatherAnswer {
            enabled: true,
            forecast: None,
            error: Some("The weather service answers 403.".into()),
        });
        let o = outdoor(&i).outdoor.unwrap();
        assert_eq!(
            (o.level, o.note.as_str()),
            ("unknown", "The weather service answers 403.")
        );
        i.weather = None;
        assert!(outdoor(&i).outdoor.is_none());
        // A forecast that ended long ago is none.
        let mut old = input(None, false);
        old.sensors.now = 60.0 * 3600.0;
        assert_eq!(outdoor(&old).outdoor.unwrap().level, "unknown");
    }
}
