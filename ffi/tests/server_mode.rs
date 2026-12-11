//! A monitor in server mode, against a small HTTP server that answers from
//! a parity fixture, builds the same scene as the parity test.
#![cfg(feature = "server")]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use serde_json::Value;
use thermopro_core::view::{self, Input};
use thermopro_ffi::Monitor;

fn serve(fixture: PathBuf) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            reader.read_line(&mut line).unwrap();
            while {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap() > 2
            } {}
            let path = line.split_whitespace().nth(1).unwrap_or("/");
            let name = path.split('?').next().unwrap().trim_start_matches("/api/");
            let (status, body) =
                match std::fs::read(fixture.join("api").join(format!("{name}.json"))) {
                    Ok(b) => ("200 OK", b),
                    Err(_) => ("404 Not Found", Vec::new()),
                };
            let head = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    format!("http://{addr}")
}

fn from<T: serde::de::DeserializeOwned>(v: Option<Value>) -> Option<T> {
    v.map(|v| serde_json::from_value(v).unwrap())
}

fn read(dir: &Path, name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
}

/// Every fixture: the scene through HTTP is the scene the parity test
/// builds from the same files, which the parity test compares with the page.
#[test]
fn server_mode_builds_the_parity_scene() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../parity/fixtures");
    for entry in std::fs::read_dir(root).unwrap() {
        let dir = entry.unwrap().path();
        let api = |n: &str| -> Option<Value> {
            let p = dir.join("api").join(format!("{n}.json"));
            p.exists().then(|| read(&dir, &format!("api/{n}.json")))
        };
        let input = Input {
            config: from(api("config")).unwrap(),
            sensors: from(api("sensors")).unwrap(),
            timeline: from(api("timeline")),
            ac: from(api("ac")),
            history: from(api("history")),
            view: serde_json::from_value(read(&dir, "view.json")).unwrap(),
        };
        let want = serde_json::to_value(view::scene(&input)).unwrap();
        let monitor = Monitor::server(serve(dir.clone())).unwrap();
        let got: Value =
            serde_json::from_str(&monitor.scene(read(&dir, "view.json").to_string()).unwrap())
                .unwrap();
        assert_eq!(got, want, "{}", dir.display());
    }
}

/// The chart an app loads by itself is the scene's chart, with the water in
/// grams and the extremes per slot; `chart: false` leaves the scene's out.
#[test]
fn the_chart_comes_apart_from_the_scene() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../parity/fixtures");
    let mut charts = 0;
    for entry in std::fs::read_dir(root).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.join("api/history.json").exists() {
            continue;
        }
        let monitor = Monitor::server(serve(dir.clone())).unwrap();
        let mut view = read(&dir, "view.json");
        let parse = |s: String| serde_json::from_str::<Value>(&s).unwrap();
        let scene = parse(monitor.scene(view.to_string()).unwrap());
        view["chart"] = false.into();
        assert!(parse(monitor.scene(view.to_string()).unwrap())["chart"].is_null());
        if scene["chart"].is_null() {
            continue;
        }
        charts += 1;
        let chart = parse(monitor.chart("A1B2".into(), 0, 10, 300).unwrap());
        for (k, v) in scene["chart"].as_object().unwrap() {
            assert_eq!(&chart[k], v, "{} {k}", dir.display());
        }
        let n = chart["n"].as_u64().unwrap() as usize;
        for k in ["grams", "low", "high"] {
            let a = chart[k].as_array().unwrap();
            assert_eq!(a.len(), n);
            for (v, t) in a.iter().zip(chart["temperature"].as_array().unwrap()) {
                assert_eq!(v.is_null(), t.is_null(), "{k}");
            }
        }
    }
    assert!(charts > 0);
}

#[test]
fn server_address_must_be_http() {
    assert!(Monitor::server("climate:8080".into()).is_err());
}
