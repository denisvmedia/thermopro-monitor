//! What to wear outside. The rules know only the weather, not the plan or
//! the sensors.

/// The weather some time from now.
#[derive(Debug, Clone, Default)]
pub struct Moment {
    /// Hours from now; 0 is now.
    pub ahead: f64,
    pub temperature: f64,
    pub humidity: Option<f64>,
    /// Meters per second.
    pub wind: f64,
    pub gust: f64,
    /// Millimeters per hour.
    pub rain: f64,
    /// Percent.
    pub rain_chance: Option<f64>,
    pub thunder: f64,
    pub uv: f64,
    pub snow: bool,
}

/// One thing to put on or to take along.
#[derive(Debug, Clone, PartialEq)]
pub struct Wear {
    pub what: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    pub text: String,
    pub urgent: bool,
    pub warm: bool,
    /// Its part in the name of the picture, see [`figure`]. Empty: the picture
    /// does not show it.
    pub drawn: &'static str,
}

/// How far ahead a day outside goes, in hours.
pub const DAY: f64 = 10.0;

impl Moment {
    /// The apparent temperature of Steadman, as weather services give it: how
    /// warm the air feels in the shade with its humidity and the wind.
    pub fn feels(&self) -> f64 {
        let t = self.temperature;
        let vapor =
            self.humidity.unwrap_or(60.0) / 100.0 * 6.105 * f64::exp(17.27 * t / (237.7 + t));
        t + 0.33 * vapor - 0.70 * self.wind - 4.0
    }

    /// Enough rain or snow to get wet, and likely enough to count.
    pub fn wet(&self) -> bool {
        self.rain >= 0.2 && self.rain_chance.is_none_or(|c| c >= 35.0)
    }
}

/// When something begins, for the middle of a sentence.
fn when(ahead: f64) -> String {
    match ahead {
        a if a < 0.5 => "now".into(),
        a if a < 1.5 => "in about an hour".into(),
        a => format!("in about {:.0} hours", a.round()),
    }
}

/// What to wear for the next hours. `deg` writes a temperature and `speed`
/// a wind on the person's scale. The first moment is now.
pub fn wear(
    moments: &[Moment],
    deg: impl Fn(f64) -> String,
    speed: impl Fn(f64) -> String,
) -> Vec<Wear> {
    let day: Vec<&Moment> = moments.iter().filter(|m| m.ahead <= DAY).collect();
    let Some(now) = day.first() else {
        return Vec::new();
    };
    let mut all = Vec::new();
    let mut add = |what, icon, title, text: String, urgent, warm, drawn| {
        all.push(Wear {
            what,
            icon,
            title,
            text,
            urgent,
            warm,
            drawn,
        });
    };
    let coldest = |from: f64, to: f64| {
        let hours = day.iter().filter(|m| m.ahead >= from && m.ahead <= to);
        hours.min_by(|a, b| a.feels().total_cmp(&b.feels()))
    };
    let base = coldest(0.0, 3.0).map_or(now.feels(), |m| m.feels());
    let (title, text, drawn) = match base {
        f if f >= 26.0 => (
            "Light clothes",
            "Shorts or a light dress, and a hat in the sun.",
            "hot",
        ),
        f if f >= 20.0 => ("A T-shirt", "With light trousers or a skirt.", "warm"),
        f if f >= 14.0 => ("Long sleeves", "A shirt or a thin sweater.", "mild"),
        f if f >= 8.0 => ("A light jacket", "Over a shirt or a thin sweater.", "cool"),
        f if f >= 2.0 => (
            "A warm jacket",
            "With a sweater, and a hat for a longer walk.",
            "chilly",
        ),
        f if f >= -6.0 => ("A winter coat", "With a hat and gloves.", "cold"),
        f if f >= -15.0 => (
            "A winter coat and warm layers",
            "A sweater, a hat, gloves, a scarf and warm shoes.",
            "freezing",
        ),
        _ => (
            "The warmest you have",
            "Thermal underwear, a down coat, a hat, mittens and a scarf. Do not stay out long.",
            "freezing",
        ),
    };
    let icon = if base >= 14.0 { "i-shirt" } else { "i-coat" };
    let text = format!("It feels like {}. {text}", deg(base));
    add(
        "clothes",
        icon,
        title,
        text,
        base < -15.0,
        base < 14.0,
        drawn,
    );

    if let Some(later) = coldest(3.0, DAY).filter(|m| m.feels() <= base - 5.0) {
        let text = format!(
            "It feels like {} {}.",
            deg(later.feels()),
            when(later.ahead)
        );
        add(
            "layer",
            "i-coat",
            "Take a warmer layer",
            text,
            false,
            true,
            "",
        );
    }
    let warmest = day.iter().max_by(|a, b| a.feels().total_cmp(&b.feels()));
    if let Some(later) = warmest.filter(|m| m.feels() >= base + 8.0 && m.feels() >= 14.0) {
        let text = format!(
            "It feels like {} {}.",
            deg(later.feels()),
            when(later.ahead)
        );
        add(
            "layers",
            "i-shirt",
            "Dress in layers",
            text,
            false,
            false,
            "",
        );
    }

    let wet = |snow: bool| day.iter().find(|m| m.wet() && m.snow == snow);
    if let Some(rain) = wet(false) {
        let gust = day
            .iter()
            .filter(|m| m.wet())
            .map(|m| m.gust)
            .fold(0.0, f64::max);
        let begins = format!("Rain {}", when(rain.ahead));
        if gust >= 11.0 {
            let text = format!(
                "{begins}, with gusts of {}: too strong for an umbrella.",
                speed(gust)
            );
            add(
                "rain",
                "i-umbrella",
                "A raincoat",
                text,
                false,
                false,
                "raincoat",
            );
        } else {
            add(
                "rain",
                "i-umbrella",
                "An umbrella",
                format!("{begins}."),
                false,
                false,
                "umbrella",
            );
        }
    }
    if let Some(snow) = wet(true) {
        let text = format!("Snow {}.", when(snow.ahead));
        add("snow", "i-snow", "Waterproof shoes", text, false, false, "");
    }
    // Rain on frozen ground, or wet ground that freezes later.
    let ice = day.iter().enumerate().find(|(i, m)| {
        let was_wet = day[..=*i].iter().any(|m| m.wet() && !m.snow);
        was_wet && m.temperature <= 0.5
    });
    if let Some((_, ice)) = ice {
        let text = format!("Wet ground can freeze {}.", when(ice.ahead));
        add(
            "ice",
            "i-snow",
            "Shoes with a good grip",
            text,
            true,
            false,
            "",
        );
    }
    let sun = day
        .iter()
        .filter(|m| m.uv >= 3.0)
        .max_by(|a, b| a.uv.total_cmp(&b.uv));
    if let Some(sun) = sun {
        let text = format!("The UV index is {:.0} {}.", sun.uv, when(sun.ahead));
        add(
            "sun",
            "i-sun",
            "Sunscreen and sunglasses",
            text,
            sun.uv >= 7.5,
            true,
            "sunglasses",
        );
    }
    if let Some(storm) = day.iter().find(|m| m.thunder >= 30.0) {
        let text = format!("Possible {}. Stay near a building.", when(storm.ahead));
        add("thunder", "i-bolt", "Thunderstorms", text, true, false, "");
    }
    let gust = day.iter().max_by(|a, b| a.gust.total_cmp(&b.gust));
    if let Some(gust) = gust.filter(|m| m.gust >= 17.0) {
        let text = format!(
            "Gusts of {} {}. Keep away from trees.",
            speed(gust.gust),
            when(gust.ahead)
        );
        add("wind", "i-wind", "Strong wind", text, true, false, "");
    }
    all
}

/// The name of the picture of a girl and a boy who follow this advice, such
/// as `cool-umbrella`, see [`crate::figures`].
pub fn figure(all: &[Wear]) -> Option<String> {
    let has = |drawn| all.iter().any(|w| w.drawn == drawn);
    let mut name = match all.first()?.drawn {
        // A raincoat alone is too thin in the cold: there the coat stays.
        dress @ ("cold" | "freezing") => dress,
        _ if has("raincoat") => "raincoat",
        dress => dress,
    }
    .to_string();
    for extra in ["umbrella", "sunglasses"] {
        if has(extra) {
            name = name + "-" + extra;
        }
    }
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(temperature: f64) -> Vec<Moment> {
        (0..=12)
            .map(|h| Moment {
                ahead: h as f64,
                temperature,
                humidity: Some(60.0),
                wind: 2.0,
                ..Default::default()
            })
            .collect()
    }

    fn list(day: &[Moment]) -> Vec<String> {
        let deg = |t: f64| format!("{t:.0}°");
        let speed = |v: f64| format!("{:.0} km/h", v * 3.6);
        let all = wear(day, deg, speed);
        all.iter().map(|w| w.title.to_string()).collect()
    }

    #[test]
    fn it_feels_colder_in_the_wind_and_warmer_in_damp_heat() {
        let at = |temperature, humidity, wind| {
            Moment {
                temperature,
                humidity: Some(humidity),
                wind,
                ..Default::default()
            }
            .feels()
        };
        assert!((at(20.0, 50.0, 2.0) - 18.5).abs() < 0.1);
        assert!(at(0.0, 80.0, 8.0) < -7.0);
        assert!(at(32.0, 70.0, 1.0) > 37.0);
    }

    #[test]
    fn the_clothes_follow_the_temperature() {
        let first = |t| list(&day(t)).remove(0);
        assert_eq!(first(31.0), "Light clothes");
        assert_eq!(first(23.0), "A T-shirt");
        assert_eq!(first(18.0), "Long sleeves");
        assert_eq!(first(13.0), "A light jacket");
        assert_eq!(first(7.0), "A warm jacket");
        assert_eq!(first(0.0), "A winter coat");
        assert_eq!(first(-8.0), "A winter coat and warm layers");
        assert_eq!(first(-20.0), "The warmest you have");
        assert!(list(&[]).is_empty());
    }

    #[test]
    fn the_next_hours_count_and_the_next_day_does_not() {
        let mut d = day(20.0);
        d[8].temperature = 12.0;
        assert_eq!(list(&d), ["Long sleeves", "Take a warmer layer"]);
        let mut d = day(6.0);
        d[5].temperature = 21.0;
        assert_eq!(list(&d), ["A warm jacket", "Dress in layers"]);
        let mut d = day(20.0);
        d[12].rain = 5.0;
        assert_eq!(list(&d), ["Long sleeves"]);
    }

    #[test]
    fn rain_snow_ice_sun_and_storms() {
        let mut d = day(13.0);
        (d[4].rain, d[4].rain_chance) = (1.0, Some(80.0));
        assert_eq!(list(&d)[1..], ["An umbrella"]);
        d[4].gust = 13.0;
        assert_eq!(list(&d)[1..], ["A raincoat"]);
        d[4].rain_chance = Some(10.0);
        assert_eq!(list(&d).len(), 1);

        let mut d = day(1.0);
        d[2].rain = 1.0;
        d[6].temperature = -1.0;
        assert_eq!(list(&d)[1..], ["An umbrella", "Shoes with a good grip"]);
        (d[2].snow, d[2].temperature) = (true, 0.0);
        assert_eq!(list(&d)[1..], ["Waterproof shoes"]);

        let mut d = day(28.0);
        (d[3].uv, d[7].thunder, d[7].gust) = (8.0, 60.0, 22.0);
        let all = wear(
            &d,
            |t| format!("{t:.0}°"),
            |v| format!("{:.0} km/h", v * 3.6),
        );
        let last: Vec<_> = all[1..].iter().map(|w| (w.title, w.urgent)).collect();
        assert_eq!(
            last,
            [
                ("Sunscreen and sunglasses", true),
                ("Thunderstorms", true),
                ("Strong wind", true)
            ]
        );
        assert_eq!(
            all[2].text,
            "Possible in about 7 hours. Stay near a building."
        );
        assert_eq!(
            all[3].text,
            "Gusts of 79 km/h in about 7 hours. Keep away from trees."
        );
    }

    #[test]
    fn the_picture_shows_what_the_advice_says() {
        let picture = |d: &[Moment]| figure(&wear(d, |t| t.to_string(), |v| v.to_string()));
        assert_eq!(picture(&[]), None);
        assert_eq!(picture(&day(18.0)).unwrap(), "mild");
        assert_eq!(picture(&day(-20.0)).unwrap(), "freezing");

        let mut d = day(13.0);
        d[4].rain = 1.0;
        assert_eq!(picture(&d).unwrap(), "cool-umbrella");
        d[1].uv = 4.0;
        assert_eq!(picture(&d).unwrap(), "cool-umbrella-sunglasses");
        d[4].gust = 13.0;
        assert_eq!(picture(&d).unwrap(), "raincoat-sunglasses");

        let mut d = day(0.0);
        (d[4].rain, d[4].gust) = (1.0, 13.0);
        assert_eq!(picture(&d).unwrap(), "cold");
    }

    #[test]
    fn every_dress_has_its_pictures() {
        for felt in -30..40 {
            for (rain, gust) in [(0.0, 0.0), (1.0, 0.0), (1.0, 13.0)] {
                for uv in [0.0, 5.0] {
                    let mut d = day(felt as f64);
                    (d[1].rain, d[1].gust, d[1].uv) = (rain, gust, uv);
                    let name = figure(&wear(&d, |_| String::new(), |_| String::new())).unwrap();
                    assert!(crate::figures::picture(&name).is_some(), "{name}");
                }
            }
        }
    }
}
