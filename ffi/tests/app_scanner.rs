//! Exercise the transport used by the Android BLE scanner without a radio.

use serde_json::Value;
use thermopro_ffi::Monitor;

#[test]
fn the_app_scanner_feeds_the_shared_scene_and_persists_readings() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("history.db").to_str().unwrap().to_owned();
    let monitor = Monitor::local_with_app_scanner(None, database.clone()).unwrap();
    let seen = (thermopro_core::live::now() * 1000.0) as i64;
    let packet = |name: &str, address: &str, id, data: &[u8], timestamp| {
        monitor.receive_advertisement(
            name.into(),
            address.into(),
            id,
            data.to_vec(),
            -77,
            timestamp,
        )
    };
    let frame = [0x00, 0x4c, 0x22, 0x1b, 0x01];
    assert!(!packet("TP358S (A1B2)", "", 0x1cc2, &frame, seen));
    monitor.set_app_scanning(true);
    assert!(!packet("Headphones", "", 0x1cc2, &frame, seen));
    assert!(!packet("TP358S", "bad", 0x1cc2, &frame, seen));
    assert!(!packet("TP358S (A1B2)", "", 0x1cc2, &[0], seen));
    assert!(!packet("TP358S (A1B2)", "", 0x1cc2, &frame, seen - 70_000));
    assert!(packet(
        "TP358S (A1B2)",
        "12:34:56:78:90:12",
        0x1cc2,
        &frame,
        seen
    ));
    assert!(packet(
        "TP358S",
        "12:34:56:78:A1:B2",
        0x18c2,
        &frame,
        seen - 100
    ));

    let scene: Value = serde_json::from_str(
        &monitor
            .scene(r#"{"sel":"A1B2","layer":"t","chart":false}"#.into())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(scene["pins"].as_array().unwrap().len(), 1);
    assert_eq!(scene["panel"]["temperature"], "2.8");
    assert_eq!(scene["panel"]["humidity"], "76%");
    assert_eq!(scene["panel"]["battery"].as_f64(), Some(100.0));
    assert_eq!(scene["panel"]["rssi"].as_f64(), Some(-77.0));
    monitor.pause().unwrap();
    assert!(!packet("TP358S (A1B2)", "", 0x1cc2, &frame, seen));
    drop(monitor);

    let reopened = Monitor::local_with_app_scanner(None, database).unwrap();
    let scene: Value = serde_json::from_str(
        &reopened
            .scene(r#"{"sel":"A1B2","layer":"t","chart":true}"#.into())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(scene["pins"].as_array().unwrap().len(), 1);
    assert_eq!(scene["panel"]["temperature"], "2.8");
    assert!(
        scene["chart"]["temperature"]
            .as_array()
            .unwrap()
            .iter()
            .any(Value::is_number)
    );
}
