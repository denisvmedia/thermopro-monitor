//! A monitor in server mode, against a small HTTP server that answers from
//! a parity fixture, builds the same scene as the parity test.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use serde_json::Value;
use thermopro_core::view::{self, Input};
use thermopro_ffi::{Monitor, check_server};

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
            weather: from(api("weather")),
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

/// A server that answers every request with the same status, type and body,
/// except the paths given with a body of their own.
fn answer(status: &str, kind: &str, body: &str, paths: &[(&str, &str)]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (status, kind, body) = (status.to_string(), kind.to_string(), body.to_string());
    let paths: Vec<(String, String)> = paths
        .iter()
        .map(|(p, b)| (p.to_string(), b.to_string()))
        .collect();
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
            let path = path.split('?').next().unwrap();
            let body = paths
                .iter()
                .find(|(p, _)| p == path)
                .map_or(&body, |(_, b)| b);
            // "302 Found /sign-in" redirects everything but its target.
            let (status, extra) = match status.split_once(" /") {
                Some((_, to)) if path == format!("/{to}") => ("200 OK", String::new()),
                Some((s, to)) => (s, format!("location: /{to}\r\n")),
                None => (&status[..], String::new()),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    format!("http://{addr}")
}

#[test]
fn closing_a_server_chart_runs_the_request_inside_tokio() {
    let url = answer("204 No Content", "application/json", "", &[]);
    let monitor = Monitor::server(url).unwrap();
    monitor.close_history_view("00000000-0000-0000-0000-000000000001".into(), 2);
}

#[test]
fn a_server_is_checked_before_it_is_kept() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../parity/fixtures");
    let (mut with, mut without) = (0, 0);
    for entry in std::fs::read_dir(root).unwrap() {
        let dir = entry.unwrap().path();
        let url = serve(dir.clone());
        let info = check_server(format!(" {url}/ ")).unwrap();
        assert_eq!(info.url, url);
        let sensors = read(&dir, "api/sensors.json");
        assert_eq!(
            info.thermometers as usize,
            sensors["sensors"].as_array().unwrap().len()
        );
        let ac = read(&dir, "api/ac.json");
        match info.air_conditioners {
            Some(n) => {
                assert_eq!(n as usize, ac["units"].as_array().unwrap().len());
                with += 1;
            }
            None => {
                assert_ne!(ac["enabled"], true);
                without += 1;
            }
        }
    }
    assert!(with > 0, "{with} with, {without} without air conditioners");
}

#[test]
fn a_wrong_server_is_refused_with_a_reason() {
    let refused = |url: String, why: &str| {
        let e = check_server(url.clone()).unwrap_err().to_string();
        assert!(e.contains(why), "{url}: {e}");
    };
    let json = "application/json";
    let ours = "not a thermopro-monitor";
    refused("".into(), "Enter");
    refused("climate:8080".into(), "http://");
    refused("http://".into(), "http://");
    refused("http://climate:8080/?a=b".into(), "valid");
    refused("http://127.0.0.1:1".into(), "Could not connect");
    refused(
        answer("200 OK", "text/html", "<h1>It works!</h1>", &[]),
        ours,
    );
    refused(answer("404 Not Found", "text/plain", "no", &[]), ours);
    refused(answer("200 OK", json, "{}", &[]), ours);
    refused(answer("200 OK", json, "[1, 2]", &[]), ours);
    refused(answer("502 Bad Gateway", "text/html", "", &[]), "502");
    refused(answer("401 Unauthorized", "text/plain", "", &[]), "sign in");
    refused(
        answer("302 Found /sign-in", "text/html", "<form>", &[]),
        "sign in",
    );
    let config = r#"{"control": "off", "sensors": {}}"#;
    let sensors = r#"{"now": 1000, "sensors": []}"#;
    let timeline = r#"{"from": 0, "to": 960, "step": 10, "sensors": {}}"#;
    let ac = r#"{"enabled": false, "units": []}"#;
    let good = [
        ("/api/config", config),
        ("/api/sensors", sensors),
        ("/api/timeline", timeline),
        ("/api/ac", ac),
    ];
    let info = check_server(answer("200 OK", json, "{}", &good)).unwrap();
    assert_eq!(info.air_conditioners, None);
    // One wrong answer is enough.
    for (path, body) in [
        ("/api/config", r#"{"control": "off", "plan": 5}"#),
        (
            "/api/config",
            r#"{"control": "off", "plan": {"view_box": [0, 0, 0, 0], "rooms": []}}"#,
        ),
        ("/api/sensors", r#"{"now": 1000, "sensors": [{"id": 1}]}"#),
        (
            "/api/timeline",
            r#"{"from": 0, "to": 960, "step": 0, "sensors": {}}"#,
        ),
        ("/api/ac", "oops"),
    ] {
        let mut bad = good;
        bad.iter_mut().find(|(p, _)| *p == path).unwrap().1 = body;
        refused(answer("200 OK", json, "{}", &bad), ours);
    }
}

/// Units in the answer of a server without an air conditioner service do
/// not reach the scene.
#[test]
fn no_trace_of_air_conditioners_without_a_service() {
    let config =
        r#"{"control": "open", "sensors": {}, "air_conditioners": {"Hall": {"x": 1, "y": 1}}}"#;
    let url = answer(
        "200 OK",
        "application/json",
        "{}",
        &[
            ("/api/config", config),
            ("/api/sensors", r#"{"now": 1000, "sensors": []}"#),
            (
                "/api/ac",
                r#"{"enabled": false, "units": [{"name": "Hall", "status": "ON"}]}"#,
            ),
            (
                "/api/timeline",
                r#"{"from": 0, "to": 960, "step": 10, "sensors": {}}"#,
            ),
        ],
    );
    let scene = Monitor::server(url).unwrap().scene("{}".into()).unwrap();
    assert!(
        !scene.contains("Hall") && !scene.contains("i-ac"),
        "{scene}"
    );
}

#[test]
fn server_address_must_be_http() {
    assert!(Monitor::server("climate:8080".into()).is_err());
}

#[test]
fn the_chart_receives_the_servers_recovery_status() {
    let url = answer(
        "200 OK",
        "application/json",
        "{}",
        &[(
            "/api/live",
            r#"{"thermometer_history":{"A1B2":"reading"},"thermometer_history_supported":{"A1B2":true,"C3D4":false}}"#,
        )],
    );
    let monitor = Monitor::server(url).unwrap();
    let status: Value = serde_json::from_str(&monitor.thermometer_status("A1B2".into())).unwrap();
    assert_eq!(status["history"], "reading");
    assert_eq!(status["historySupported"], true);
    assert_eq!(status["canSetClock"], false);
    let status: Value = serde_json::from_str(&monitor.thermometer_status("C3D4".into())).unwrap();
    assert!(status["history"].is_null());
    assert_eq!(status["historySupported"], false);
    let status: Value = serde_json::from_str(&monitor.thermometer_status("AA22".into())).unwrap();
    assert!(status["historySupported"].is_null());
}

#[test]
fn the_scene_can_include_server_controls_and_pending_fields() {
    let paths = [
        (
            "/api/config",
            r#"{"control":"sign-in","sign_in":"/login","user_info":"/whoami"}"#,
        ),
        ("/api/sensors", r#"{"now":1000,"sensors":[]}"#),
        (
            "/api/timeline",
            r#"{"from":0,"to":960,"step":10,"sensors":{}}"#,
        ),
        (
            "/api/ac",
            r#"{"enabled":true,"connected":true,"units":[{"name":"Study","pending":["status"],"supported":{"mode":["HEAT"],"fan_mode":["AUTO"]}}]}"#,
        ),
    ];
    let url = answer("200 OK", "application/json", "{}", &paths);
    let monitor = Monitor::server(url.clone()).unwrap();
    let scene = |flags: &str| -> Value {
        serde_json::from_str(&monitor.scene(flags.into()).unwrap()).unwrap()
    };
    assert!(scene(r#"{"chart":false}"#).get("ac_controls").is_none());
    let flags = r#"{"chart":false,"ac_controls":true}"#;
    let controls = &scene(flags)["ac_controls"];
    assert_eq!(controls["control"], "sign-in");
    assert_eq!(controls["sign_in"], format!("{url}/login"));
    assert_eq!(controls["signed_in"], false);
    assert_eq!(controls["units"][0]["pending"][0], "status");
    assert_eq!(controls["units"][0]["supported"]["fan_mode"][0], "AUTO");
    monitor.set_session(Some("test-session=abc".into()));
    assert_eq!(scene(flags)["ac_controls"]["signed_in"], true);
    monitor.set_session(None);
    assert_eq!(scene(flags)["ac_controls"]["signed_in"], false);
}

#[test]
fn auth_probes_do_not_accept_a_different_origin_or_login_redirects() {
    let other_server = answer("200 OK", "application/json", "{}", &[]);
    let config =
        serde_json::json!({"control":"sign-in","user_info":format!("{other_server}/whoami")})
            .to_string();
    let local_server = answer(
        "200 OK",
        "application/json",
        r#"{"enabled":true}"#,
        &[("/api/config", &config)],
    );
    let monitor = Monitor::server(local_server).unwrap();
    monitor.set_session(Some("test-session=abc".into()));
    let response: Value = serde_json::from_str(&monitor.air_conditioners().unwrap()).unwrap();
    assert_eq!(response["signed_in"], false);

    let redirect = answer("302 Found /sign-in", "text/html", "<form>", &[]);
    let monitor = Monitor::server(redirect).unwrap();
    let error = monitor
        .change_air_conditioner("Study".into(), r#"{"status":"ON"}"#.into())
        .unwrap_err()
        .to_string();
    assert!(error.contains("Sign in"), "{error}");
}
