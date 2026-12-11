//! The demo builds a full scene without Bluetooth, a network or a file.

use serde_json::Value;
use thermopro_ffi::Monitor;

#[test]
fn the_demo_has_a_plan_readings_and_history() {
    let m = Monitor::demo(3600).unwrap();
    // The first readings come right after the start.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene: Value =
        serde_json::from_str(&m.scene(r#"{"layer":"t","sel":"9C0D"}"#.into()).unwrap()).unwrap();
    assert_eq!(scene["rooms"].as_array().unwrap().len(), 5);
    let pins = scene["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 4);
    assert!(pins.iter().all(|p| p["stale"] == false));
    assert_eq!(scene["air_conditioners"].as_array().unwrap().len(), 0);
    assert_eq!(scene["panel"]["name"], "Kitchen");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let chart: Value =
        serde_json::from_str(&m.chart("9C0D".into(), now - 7 * 86_400, now, 300).unwrap()).unwrap();
    let line = chart["temperature"].as_array().unwrap();
    assert!(line.iter().filter(|v| !v.is_null()).count() > 250);
    m.pause().unwrap();
    m.resume();
}
