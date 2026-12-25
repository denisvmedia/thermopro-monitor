//! The forecast of a weather service that the person chose.
//!
//! Nothing is asked until the person enters the address of a service and
//! where home is. The place is rounded to about a kilometer. A forecast is
//! asked only when somebody looks, and not again before the service says
//! that it has a new one.
//!
//! The program has no service of its own and prefers none. It recognizes the
//! format by the answer, so an own proxy in front of a service works too:
//! Locationforecast 2.0 of MET Norway, Open-Meteo, and Bright Sky with the
//! data of the DWD. What each wants in a request follows from the end of the
//! address. For any other address, `{lat}` and `{lon}` in it say where the
//! place goes.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::{StatusCode, Url, header};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Notify;

use crate::config::WeatherPlace;
use crate::live::now;

const HOUR: f64 = 3600.0;
/// A forecast is kept this long when the service stops answering.
const KEEP: f64 = 12.0 * HOUR;
/// The larger answers of the known services have about 100 KB.
const LARGEST: usize = 4 << 20;
const AGENT: &str = concat!(
    "HeatPlan/",
    env!("CARGO_PKG_VERSION"),
    " github.com/denisvmedia/thermopro-monitor"
);

/// Whose data it is, as their license asks to say.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub text: String,
    pub link: String,
    pub license: String,
    pub license_link: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    pub credit: Credit,
    pub hours: Vec<Hour>,
}

/// The weather from `time` on, for an hour, or later in the forecast for
/// several.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Hour {
    /// Unix seconds.
    pub time: f64,
    pub temperature: f64,
    #[serde(default)]
    pub humidity: Option<f64>,
    /// Meters per second, 10 m above the ground.
    #[serde(default)]
    pub wind: f64,
    #[serde(default)]
    pub gust: Option<f64>,
    /// Millimeters per hour, of water also for snow.
    #[serde(default)]
    pub rain: f64,
    /// Percent.
    #[serde(default)]
    pub rain_chance: Option<f64>,
    #[serde(default)]
    pub thunder: Option<f64>,
    /// The UV index under the forecast clouds.
    #[serde(default)]
    pub uv: Option<f64>,
    #[serde(default)]
    pub snow: bool,
}

/// What `/api/weather` answers. It does not say where home is.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeatherAnswer {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forecast: Option<Forecast>,
    /// Why there is no forecast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Days since 1970 in the Gregorian calendar, with years from March on.
fn days(y: i64, m: i64, day: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, moved, year) = (y.div_euclid(400), (m + 9) % 12, y.rem_euclid(400));
    era * 146_097 + year * 365 + year / 4 - year / 100 + (153 * moved + 2) / 5 + day - 1 - 719_468
}

/// Unix seconds of a time such as 2026-12-25T20:00:00Z, also with an offset
/// such as +01:00 in place of the Z.
fn unix(text: &str) -> Option<f64> {
    let (date, time) = text.split_once('T')?;
    let (time, offset) = match time.find(['Z', '+', '-']) {
        Some(i) if &time[i..] == "Z" => (&time[..i], 0.0),
        Some(i) => {
            let (h, m) = time[i + 1..].split_once(':')?;
            let east = h.parse::<f64>().ok()? * HOUR + m.parse::<f64>().ok()? * 60.0;
            (
                &time[..i],
                if time[i..].starts_with('-') {
                    -east
                } else {
                    east
                },
            )
        }
        None => return None,
    };
    let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let mut t = time.splitn(3, ':').map(|p| p.parse::<f64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let (h, min, sec) = (t.next()??, t.next()??, t.next().flatten().unwrap_or(0.0));
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days(y, m, day) as f64 * 86_400.0 + h * HOUR + min * 60.0 + sec - offset)
}

/// The day of a time in UTC, as 2026-12-25.
fn day(time: f64) -> String {
    let wanted = (time / 86_400.0).floor() as i64;
    let mut y = 1970 + wanted.div_euclid(366);
    while days(y + 1, 1, 1) <= wanted {
        y += 1;
    }
    let mut m = 1;
    while m < 12 && days(y, m + 1, 1) <= wanted {
        m += 1;
    }
    format!("{y:04}-{m:02}-{:02}", wanted - days(y, m, 1) + 1)
}

/// The UV index under clouds, from the one for a clear sky.
fn under_clouds(uv: f64, clouds: Option<f64>) -> f64 {
    uv * (1.0 - 0.75 * (clouds.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0).powf(3.4))
}

/// Reads an answer of any known service.
pub fn parse(answer: &Value) -> Result<Forecast, String> {
    let known = [met_norway, open_meteo, bright_sky];
    let found = known.iter().find_map(|read| read(answer));
    found.filter(|f| !f.hours.is_empty()).ok_or_else(|| {
        "The answer is in a format that HeatPlan does not know. It knows MET Norway (Locationforecast 2.0), Open-Meteo and Bright Sky.".into()
    })
}

fn credit(text: &str, link: &str, license: &str, license_link: &str) -> Credit {
    let [text, link, license, license_link] = [text, link, license, license_link].map(String::from);
    Credit {
        text,
        link,
        license,
        license_link,
    }
}

const CC_BY: [&str; 2] = ["CC BY 4.0", "https://creativecommons.org/licenses/by/4.0/"];

/// Locationforecast 2.0, `compact` or `complete`.
fn met_norway(answer: &Value) -> Option<Forecast> {
    let series = answer.pointer("/properties/timeseries")?.as_array()?;
    let hour = |entry: &Value| {
        let num = |path: String| entry.pointer(&path).and_then(Value::as_f64);
        let at = |name: &str| num(format!("/data/instant/details/{name}"));
        let (next, long) = if entry.pointer("/data/next_1_hours").is_some() {
            ("next_1_hours", 1.0)
        } else {
            ("next_6_hours", 6.0)
        };
        let ahead = |name: &str| num(format!("/data/{next}/details/{name}"));
        let symbol = entry
            .pointer(&format!("/data/{next}/summary/symbol_code"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        Some(Hour {
            time: unix(entry.get("time")?.as_str()?)?,
            temperature: at("air_temperature")?,
            humidity: at("relative_humidity"),
            wind: at("wind_speed").unwrap_or(0.0),
            gust: at("wind_speed_of_gust"),
            rain: ahead("precipitation_amount").unwrap_or(0.0) / long,
            rain_chance: ahead("probability_of_precipitation"),
            thunder: ahead("probability_of_thunder")
                .or_else(|| symbol.contains("thunder").then_some(LIKELY)),
            uv: at("ultraviolet_index_clear_sky")
                .map(|uv| under_clouds(uv, at("cloud_area_fraction"))),
            snow: symbol.contains("snow") || symbol.contains("sleet"),
        })
    };
    Some(Forecast {
        credit: credit(
            "Based on data from MET Norway",
            "https://www.met.no/en",
            CC_BY[0],
            CC_BY[1],
        ),
        hours: series.iter().filter_map(hour).collect(),
    })
}

/// A thunderstorm that a service names without a probability.
const LIKELY: f64 = 60.0;

/// Open-Meteo's `/v1/forecast` with the variables that [`address`] asks for.
fn open_meteo(answer: &Value) -> Option<Forecast> {
    let hourly = answer.get("hourly")?;
    let times = hourly.get("time")?.as_array()?;
    let hours = (0..times.len()).filter_map(|i| {
        let at = |name: &str| hourly.get(name)?.get(i)?.as_f64();
        let code = at("weather_code").unwrap_or(0.0) as i64;
        Some(Hour {
            time: times[i].as_f64()?,
            temperature: at("temperature_2m")?,
            humidity: at("relative_humidity_2m"),
            wind: at("wind_speed_10m").unwrap_or(0.0),
            gust: at("wind_gusts_10m"),
            rain: at("precipitation").unwrap_or(0.0),
            rain_chance: at("precipitation_probability"),
            thunder: (code >= 95).then_some(LIKELY),
            uv: at("uv_index"),
            snow: matches!(code, 71..=77 | 85 | 86),
        })
    });
    Some(Forecast {
        credit: credit(
            "Weather data by Open-Meteo.com",
            "https://open-meteo.com/",
            CC_BY[0],
            CC_BY[1],
        ),
        hours: from_the_hour_before(hours.collect()),
    })
}

/// Bright Sky's `/weather` in its default units, with km/h.
fn bright_sky(answer: &Value) -> Option<Forecast> {
    let records = answer.get("weather")?.as_array()?;
    let hours = records.iter().filter_map(|r| {
        let at = |name: &str| r.get(name)?.as_f64();
        let condition = r.get("condition").and_then(Value::as_str).unwrap_or("");
        Some(Hour {
            time: unix(r.get("timestamp")?.as_str()?)?,
            temperature: at("temperature")?,
            humidity: at("relative_humidity"),
            wind: at("wind_speed").unwrap_or(0.0) / 3.6,
            gust: at("wind_gust_speed").map(|v| v / 3.6),
            rain: at("precipitation").unwrap_or(0.0),
            rain_chance: at("precipitation_probability"),
            thunder: (condition == "thunderstorm").then_some(LIKELY),
            uv: None,
            snow: matches!(condition, "snow" | "sleet"),
        })
    });
    Some(Forecast {
        credit: credit(
            "Source: Deutscher Wetterdienst, through Bright Sky",
            "https://brightsky.dev/",
            "Terms of the DWD",
            "https://www.dwd.de/EN/service/legal_notice/legal_notice.html",
        ),
        hours: from_the_hour_before(hours.collect()),
    })
}

/// Some services give rain, gusts and the like for the hour before a time.
/// Here they are for the hour after it.
fn from_the_hour_before(mut hours: Vec<Hour>) -> Vec<Hour> {
    for i in 1..hours.len() {
        let next = hours[i].clone();
        hours[i - 1] = Hour {
            time: hours[i - 1].time,
            temperature: hours[i - 1].temperature,
            humidity: hours[i - 1].humidity,
            wind: hours[i - 1].wind,
            ..next
        };
    }
    hours.pop();
    hours
}

/// The address with the place in it, rounded to two decimals, and with what
/// the service at such an address needs.
fn address(place: &WeatherPlace, now: f64) -> Result<Url, String> {
    let (lat, lon) = (
        format!("{:.2}", place.latitude),
        format!("{:.2}", place.longitude),
    );
    let text = place.url.trim();
    let placed = text.contains("{lat}") && text.contains("{lon}");
    let mut url = Url::parse(&text.replace("{lat}", &lat).replace("{lon}", &lon))
        .map_err(|e| format!("The address is wrong: {e}."))?;
    let path = url.path().trim_end_matches('/').to_string();
    let mut wanted: Vec<(&str, String)> = Vec::new();
    let mut names = ["lat", "lon"];
    // OpenWeather has addresses with the same ends, and a key named appid.
    let key = url.query_pairs().any(|(k, _)| k == "appid");
    if path.ends_with("/forecast") && !key {
        names = ["latitude", "longitude"];
        wanted = vec![
            ("hourly", "temperature_2m,relative_humidity_2m,wind_speed_10m,wind_gusts_10m,precipitation,precipitation_probability,uv_index,weather_code".into()),
            ("wind_speed_unit", "ms".into()),
            ("timeformat", "unixtime".into()),
            ("forecast_days", "3".into()),
        ];
    } else if path.ends_with("/weather") && !key {
        wanted = vec![("date", day(now)), ("last_date", day(now + 2.0 * 86_400.0))];
    }
    if !placed {
        wanted.extend(names.into_iter().zip([lat, lon]));
    }
    // What the person wrote stays, such as a key; an example's place does not.
    let rest: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| wanted.iter().all(|(name, _)| k != name))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(rest)
        .extend_pairs(wanted);
    if url.query() == Some("") {
        url.set_query(None);
    }
    Ok(url)
}

#[derive(Default)]
struct State {
    place: Option<WeatherPlace>,
    forecast: Option<Forecast>,
    fetched: f64,
    last_modified: Option<String>,
    error: Option<String>,
    failures: u32,
    /// Not before this time again.
    next: f64,
    busy: bool,
}

/// What a person has to know and confirm before the program asks a service.
/// All apps show this same text next to the address.
pub fn notice(url: &str) -> String {
    let host = Url::parse(url.trim()).ok();
    let host = host
        .as_ref()
        .and_then(Url::host_str)
        .unwrap_or("this service");
    format!(
        "By adding this address you confirm that you have the right to use the service and that you agree to its terms. HeatPlan does not provide the service. It sends {host} the place of your home, rounded to about 1 km. The service also sees your IP address."
    )
}

/// The place in a text such as "59.91, 10.75", as map apps copy it.
pub fn coordinates(text: &str) -> Option<(f64, f64)> {
    let parts: Vec<f64> = text
        .split([',', ' ', ';'])
        .filter(|p| !p.is_empty())
        .map(|p| p.trim_end_matches('°').parse().ok())
        .collect::<Option<_>>()?;
    match parts[..] {
        [lat, lon] if lat.abs() <= 90.0 && lon.abs() <= 180.0 => Some((lat, lon)),
        _ => None,
    }
}

/// The forecast for one place, asked when somebody wants to see it.
#[derive(Default)]
pub struct Weather {
    state: Mutex<State>,
    done: Notify,
}

enum Got {
    New(Forecast, Option<String>),
    Same,
}

impl Weather {
    pub fn new(place: Option<WeatherPlace>) -> Arc<Self> {
        let weather = Arc::new(Self::default());
        weather.set(place);
        weather
    }

    /// Another service or place, or none: then nothing is asked anymore.
    pub fn set(&self, place: Option<WeatherPlace>) {
        let mut state = self.state.lock().unwrap();
        if state.place != place {
            *state = State {
                place,
                ..State::default()
            };
        }
    }

    /// The forecast at hand. When the service may have a new one, asks it in
    /// the background: this never waits, so a plan is drawn at once and the
    /// forecast is there the next time. Needs a Tokio runtime.
    pub fn answer(self: &Arc<Self>) -> WeatherAnswer {
        let mut state = self.state.lock().unwrap();
        let Some(place) = state.place.clone() else {
            return WeatherAnswer::default();
        };
        if !state.busy && now() >= state.next {
            state.busy = true;
            let known = state.forecast.as_ref().and(state.last_modified.clone());
            let weather = self.clone();
            tokio::spawn(async move { weather.refresh(place, known).await });
        }
        let forecast = state
            .forecast
            .clone()
            .filter(|_| now() - state.fetched < KEEP);
        WeatherAnswer {
            enabled: true,
            error: state.error.clone().filter(|_| forecast.is_none()),
            forecast,
        }
    }

    async fn refresh(&self, place: WeatherPlace, known: Option<String>) {
        let got = fetch(&place, known).await;
        let mut state = self.state.lock().unwrap();
        // The person chose another place meanwhile: its state is a new one.
        if state.place.as_ref() == Some(&place) {
            let now = now();
            state.busy = false;
            match got {
                Ok((got, expires)) => {
                    if let Got::New(forecast, modified) = got {
                        state.forecast = Some(forecast);
                        state.last_modified = modified;
                    }
                    (state.fetched, state.error, state.failures) = (now, None, 0);
                    state.next = expires.unwrap_or(0.0).clamp(now + 600.0, now + 3.0 * HOUR);
                }
                Err(error) => {
                    tracing::warn!("weather: {error}");
                    state.next = now + (300.0 * 2f64.powi(state.failures.min(4) as i32)).min(HOUR);
                    state.failures += 1;
                    state.error = Some(error);
                }
            }
        }
        drop(state);
        self.done.notify_waiters();
    }
}

/// Asks once, for the check in the settings.
pub async fn check(place: &WeatherPlace) -> Result<Forecast, String> {
    match fetch(place, None).await?.0 {
        Got::New(forecast, _) => Ok(forecast),
        Got::Same => Err("The service gave no forecast.".into()),
    }
}

/// The answer, and until when it is good.
async fn fetch(place: &WeatherPlace, known: Option<String>) -> Result<(Got, Option<f64>), String> {
    let url = address(place, now())?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(AGENT)
        .build()
        .map_err(|e| e.without_url().to_string())?;
    let mut request = client.get(url);
    if let Some(known) = known {
        request = request.header(header::IF_MODIFIED_SINCE, known);
    }
    // The address has the place in it, so it must not get into a log.
    let mut res = request.send().await.map_err(|e| {
        if e.is_timeout() {
            "The weather service did not answer in time.".to_string()
        } else {
            format!("Could not reach the weather service: {}.", reason(&e))
        }
    })?;
    let text = |name| {
        let value = res.headers().get(name).and_then(|v| v.to_str().ok());
        value.map(str::to_string)
    };
    let expires = text(header::EXPIRES)
        .and_then(|v| httpdate::parse_http_date(&v).ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64());
    let modified = text(header::LAST_MODIFIED);
    match res.status() {
        StatusCode::NOT_MODIFIED => return Ok((Got::Same, expires)),
        s if !s.is_success() => return Err(format!("The weather service answers {s}.")),
        _ => {}
    }
    let mut body = Vec::new();
    while let Some(part) = res
        .chunk()
        .await
        .map_err(|_| "The weather service stopped in the middle of its answer.".to_string())?
    {
        if body.len() + part.len() > LARGEST {
            return Err("The answer of the weather service is too large.".into());
        }
        body.extend_from_slice(&part);
    }
    let answer: Value = serde_json::from_slice(&body).unwrap_or_default();
    Ok((Got::New(parse(&answer)?, modified), expires))
}

/// The innermost reason: reqwest's own text repeats the address.
fn reason(e: &dyn std::error::Error) -> String {
    let mut e = e;
    while let Some(inner) = e.source() {
        e = inner;
    }
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn place(url: String) -> WeatherPlace {
        WeatherPlace {
            url,
            latitude: 59.913_868,
            longitude: 10.752_245,
        }
    }

    fn sample() -> Value {
        serde_json::json!({ "properties": { "timeseries": [
            { "time": "2026-12-25T20:00:00Z", "data": {
                "instant": { "details": { "air_temperature": 1.5, "relative_humidity": 90.0,
                    "wind_speed": 4.0, "wind_speed_of_gust": 9.0, "cloud_area_fraction": 100.0,
                    "ultraviolet_index_clear_sky": 4.0 } },
                "next_1_hours": { "summary": { "symbol_code": "lightsnowshowers_night" },
                    "details": { "precipitation_amount": 0.6, "probability_of_precipitation": 70.0 } } } },
            { "time": "2026-12-26T00:00:00Z", "data": {
                "instant": { "details": { "air_temperature": -2.0, "wind_speed": 1.0 } },
                "next_6_hours": { "summary": { "symbol_code": "rain" },
                    "details": { "precipitation_amount": 6.0 } } } },
            { "time": "later", "data": {} },
        ] } })
    }

    #[test]
    fn times_are_read_and_written() {
        assert_eq!(unix("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(unix("2024-02-29T12:30:05Z"), Some(1_709_209_805.0));
        assert_eq!(unix("2026-12-25T20:00:00Z"), Some(1_798_228_800.0));
        assert_eq!(unix("2026-12-25T21:00:00+01:00"), Some(1_798_228_800.0));
        assert_eq!(unix("2026-12-25T18:30-01:30"), Some(1_798_228_800.0));
        assert_eq!((unix("2026-12-25"), unix("later")), (None, None));
        for text in [
            "1970-01-01",
            "2024-02-29",
            "2024-12-31",
            "2026-03-01",
            "2027-01-01",
        ] {
            assert_eq!(day(unix(&format!("{text}T23:59:59Z")).unwrap()), text);
        }
    }

    #[test]
    fn met_norway_is_read() {
        let f = parse(&sample()).unwrap();
        assert_eq!(f.hours.len(), 2);
        assert!(f.hours[0].snow && !f.hours[1].snow);
        assert_eq!(f.hours[0].uv, Some(1.0));
        assert_eq!((f.hours[0].rain, f.hours[1].rain), (0.6, 1.0));
        assert!(f.credit.text.contains("MET Norway"));
    }

    /// Both give the rain of the hour before; the last hour has none yet.
    #[test]
    fn open_meteo_and_bright_sky_are_read() {
        let f = parse(&serde_json::json!({ "hourly": {
            "time": [1_798_228_800, 1_798_232_400, 1_798_236_000],
            "temperature_2m": [4.0, 3.0, null], "relative_humidity_2m": [80, 85, 90],
            "wind_speed_10m": [2.0, 3.0, 4.0], "wind_gusts_10m": [5.0, 9.0, 11.0],
            "precipitation": [0.0, 1.2, 0.0], "precipitation_probability": [0, 90, 10],
            "uv_index": [0.0, 0.5, 0.0], "weather_code": [3, 73, 95] } }))
        .unwrap();
        let first = &f.hours[0];
        assert_eq!(f.hours.len(), 1);
        assert_eq!(
            (first.time, first.temperature, first.wind),
            (1_798_228_800.0, 4.0, 2.0)
        );
        assert_eq!((first.rain, first.gust, first.snow), (1.2, Some(9.0), true));

        let record = |hour: u32, t: f64, rain: f64, condition: &str| {
            serde_json::json!({ "timestamp": format!("2026-12-25T{hour}:00:00+00:00"),
                "temperature": t, "relative_humidity": 80, "wind_speed": 18.0,
                "wind_gust_speed": 36.0, "precipitation": rain, "condition": condition })
        };
        let f = parse(&serde_json::json!({ "weather": [
            record(20, 4.0, 0.0, "dry"), record(21, 3.0, 0.8, "thunderstorm"), record(22, 2.0, 0.0, "dry")
        ], "sources": [] }))
        .unwrap();
        let first = &f.hours[0];
        assert_eq!((f.hours.len(), first.time), (2, 1_798_228_800.0));
        assert_eq!((first.wind, first.gust, first.rain), (5.0, Some(10.0), 0.8));
        assert_eq!((first.thunder, f.hours[1].thunder), (Some(LIKELY), None));
        assert!(f.credit.text.contains("Deutscher Wetterdienst"));
    }

    #[test]
    fn coordinates_are_read_as_maps_copy_them() {
        assert_eq!(coordinates("59.9139, 10.7522"), Some((59.9139, 10.7522)));
        assert_eq!(coordinates(" -33.87° 151.21° "), Some((-33.87, 151.21)));
        for wrong in ["", "59.9", "59,91, 10,75", "95, 10", "Oslo", "1, 2, 3"] {
            assert_eq!(coordinates(wrong), None, "{wrong}");
        }
        assert!(notice("https://w.example/v1/forecast").contains("sends w.example the place"));
        assert!(notice("").contains("sends this service the place"));
    }

    #[test]
    fn other_answers_are_not() {
        for other in [
            "{}",
            "null",
            r#"{"weather": [{"id": 800}]}"#,
            r#"{"hourly": {"time": []}}"#,
            r#"{"error": true}"#,
        ] {
            let answer: Value = serde_json::from_str(other).unwrap();
            assert!(
                parse(&answer).unwrap_err().contains("does not know"),
                "{other}"
            );
        }
    }

    #[test]
    fn each_service_gets_the_place_as_it_wants_it() {
        let now = 1_798_228_800.0;
        let url = |u: &str| address(&place(u.into()), now).unwrap().to_string();
        assert_eq!(
            url("https://w.example/locationforecast/2.0/complete"),
            "https://w.example/locationforecast/2.0/complete?lat=59.91&lon=10.75"
        );
        let meteo = url(
            "https://w.example/v1/forecast?latitude=52.52&longitude=13.41&hourly=rain&apikey=k",
        );
        assert!(
            meteo.starts_with("https://w.example/v1/forecast?apikey=k&hourly=temperature_2m%2C"),
            "{meteo}"
        );
        assert!(
            meteo.ends_with("&latitude=59.91&longitude=10.75") && !meteo.contains("52.52"),
            "{meteo}"
        );
        assert_eq!(
            url("https://w.example/weather"),
            "https://w.example/weather?date=2026-12-25&last_date=2026-12-27&lat=59.91&lon=10.75"
        );
        assert_eq!(
            url("https://w.example/at/{lat},{lon}?key=a%20b"),
            "https://w.example/at/59.91,10.75?key=a+b"
        );
        assert_eq!(
            url("https://w.example/{lat}/{lon}"),
            "https://w.example/59.91/10.75"
        );
        assert!(address(&place("w.example".into()), now).is_err());
    }

    /// Answers each connection with the next text and keeps the requests.
    async fn serve(answers: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/complete", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            for answer in answers {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![0; 4096];
                let n = socket.read(&mut request).await.unwrap();
                log.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request[..n]).to_lowercase());
                socket.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        (url, seen)
    }

    /// The answer after the request that it starts has ended.
    async fn asked(weather: &Arc<Weather>) -> WeatherAnswer {
        let done = weather.done.notified();
        tokio::pin!(done);
        done.as_mut().enable();
        weather.answer();
        done.await;
        weather.answer()
    }

    fn ok(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nlast-modified: Fri, 25 Dec 2026 19:23:42 GMT\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn a_forecast_is_asked_once_until_it_expires() {
        let same = "HTTP/1.1 304 Not Modified\r\nconnection: close\r\n\r\n".to_string();
        let (url, seen) = serve(vec![ok(&sample().to_string()), same]).await;
        let weather = Weather::new(Some(place(url)));
        let first = weather.answer();
        assert!(first.enabled && first.forecast.is_none() && first.error.is_none());
        weather.done.notified().await;
        assert_eq!(weather.answer().forecast.unwrap().hours.len(), 2);
        assert_eq!(seen.lock().unwrap().len(), 1);
        {
            let first = &seen.lock().unwrap()[0];
            assert!(
                first.starts_with("get /complete?lat=59.91&lon=10.75 "),
                "{first}"
            );
            assert!(first.contains("user-agent: heatplan/"), "{first}");
        }
        // Expired: asks whether there is a newer one, and keeps the old.
        weather.state.lock().unwrap().next = 0.0;
        assert!(asked(&weather).await.forecast.is_some());
        assert!(
            seen.lock().unwrap()[1].contains("if-modified-since: fri, 25 dec 2026 19:23:42 gmt")
        );
        // Turned off: nothing is left and nothing is asked.
        weather.set(None);
        let answer = weather.answer();
        assert!(!answer.enabled && answer.forecast.is_none());
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn an_error_is_told_and_does_not_have_the_place_in_it() {
        let (url, _) = serve(vec![ok("{}")]).await;
        let weather = Weather::new(Some(place(url)));
        let answer = asked(&weather).await;
        assert!(answer.enabled && answer.forecast.is_none());
        assert!(answer.error.unwrap().contains("does not know"));
        assert!(weather.state.lock().unwrap().next > now() + 200.0);
        let error = check(&place("http://127.0.0.1:1/".into()))
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Could not reach") && !error.contains("59.9"),
            "{error}"
        );
    }
}
