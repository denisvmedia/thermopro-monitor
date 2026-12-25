//! Builds the scene of every fixture in `parity/fixtures` and compares it
//! with the scene the web page built (`scene.json`). See parity/README.md.

use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::Value;
use thermopro_core::view::{self, Input};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../parity/fixtures")
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

/// The differences between two scenes, as "path: want != got" lines.
/// Numbers are equal within 1e-6: both sides round to 4 decimals.
fn diff(want: &Value, got: &Value, path: &str, out: &mut Vec<String>) {
    match (want, got) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            if (a - b).abs() > 1e-6 {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: {} items != {} items", a.len(), b.len()));
            } else {
                for (i, (x, y)) in a.iter().zip(b).enumerate() {
                    diff(x, y, &format!("{path}[{i}]"), out);
                }
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                match (a.get(k), b.get(k)) {
                    (Some(x), Some(y)) => diff(x, y, &format!("{path}.{k}"), out),
                    (Some(_), None) => out.push(format!("{path}.{k}: missing")),
                    _ => out.push(format!("{path}.{k}: unexpected")),
                }
            }
        }
        _ if want == got => {}
        _ => out.push(format!("{path}: {want} != {got}")),
    }
}

#[test]
fn scenes_match_the_web_page() {
    let mut names: Vec<_> = fs::read_dir(fixtures())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no fixtures");
    let mut failed = Vec::new();
    for dir in names {
        let api = dir.join("api");
        let input = Input {
            config: read(&api.join("config.json")).expect("config.json"),
            sensors: read(&api.join("sensors.json")).expect("sensors.json"),
            timeline: read(&api.join("timeline.json")),
            ac: read(&api.join("ac.json")),
            history: read(&api.join("history.json")),
            weather: read(&api.join("weather.json")),
            view: read(&dir.join("view.json")).unwrap_or_default(),
        };
        // The page takes the finished card from the server's answer.
        if input.weather.is_some() && std::env::var_os("PARITY_WEATHER").is_some() {
            let answer = serde_json::to_string_pretty(&view::outdoor(&input)).unwrap();
            fs::write(api.join("weather.json"), answer + "\n").unwrap();
        }
        let got = serde_json::to_value(view::scene(&input)).unwrap();
        let want: Value =
            read(&dir.join("scene.json")).expect("scene.json: run node parity/web.mjs --update");
        let mut out = Vec::new();
        diff(&want, &got, "", &mut out);
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        if !out.is_empty() {
            eprintln!("{name}: differs from scene.json");
            for line in out.iter().take(20) {
                eprintln!("  {line}");
            }
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "scenes differ: {failed:?}");
}

/// The desktop app selects a device: a sensor's ID as `sel` gives the panel
/// of that sensor, in its room, and marks no room.
#[test]
fn a_sensor_id_selects_that_sensor() {
    let api = fixtures().join("example-live/api");
    let mut view: Value = read(&fixtures().join("example-live/view.json")).unwrap();
    view["sel"] = "A1B2".into();
    let input = Input {
        config: read(&api.join("config.json")).unwrap(),
        sensors: read(&api.join("sensors.json")).unwrap(),
        timeline: read(&api.join("timeline.json")),
        ac: read(&api.join("ac.json")),
        history: read(&api.join("history.json")),
        weather: None,
        view: serde_json::from_value(view).unwrap(),
    };
    let scene = serde_json::to_value(view::scene(&input)).unwrap();
    assert_eq!(scene["panel"]["sensor"], "A1B2");
    assert!(scene["panel"]["room"].is_string());
    assert!(
        scene["rooms"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["selected"] == false)
    );
}
