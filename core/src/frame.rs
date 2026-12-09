//! Decoding of ThermoPro advertisements.
//!
//! The TP357, TP358, TP359, TP393 and related models send their reading in
//! the manufacturer data of every advertisement. The frame is the 16-bit
//! manufacturer ID (little endian) followed by the data:
//!
//! | bytes | meaning                                      |
//! |-------|----------------------------------------------|
//! | 1-2   | temperature, tenths of a degree, signed (LE) |
//! | 3     | relative humidity, percent                   |
//! | 4     | battery level in the two low bits            |
//!
//! The temperature therefore sits partly in the manufacturer ID. BlueZ keeps
//! one manufacturer data entry per ID it has seen, so a device object that
//! has seen two temperatures holds two entries, and nothing tells which one
//! is newer. [`decode`] refuses that case; the scanner removes the device
//! from BlueZ's cache after each reading instead.
//!
//! The format follows thermopro-ble and bleparser (both MIT).

use std::collections::HashMap;

/// Model name prefixes that use this frame.
pub const NAME_PREFIXES: &[&str] = &["TP34", "TP35", "TP39", "TP59"];

/// One decoded advertisement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub temperature: f64,
    pub humidity: f64,
    /// 1 (low), 50 or 100 percent; `None` for an unknown level.
    pub battery: Option<u8>,
}

/// Whether a device name belongs to a supported thermometer.
pub fn is_thermometer(name: &str) -> bool {
    NAME_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Decodes the manufacturer data of one advertisement.
///
/// Returns `None` when there is not exactly one entry, when the frame is too
/// short, or when the sensor reports no valid value (`ff ff ff`).
pub fn decode(manufacturer_data: &HashMap<u16, Vec<u8>>) -> Option<Frame> {
    if manufacturer_data.len() != 1 {
        return None;
    }
    let (id, data) = manufacturer_data.iter().next()?;
    let mut frame = id.to_le_bytes().to_vec();
    frame.extend_from_slice(data);
    if frame.len() < 6 || frame[1..4] == [0xff, 0xff, 0xff] {
        return None;
    }
    let temperature = i16::from_le_bytes([frame[1], frame[2]]) as f64 / 10.0;
    let humidity = frame[3] as f64;
    let battery = match frame[4] & 3 {
        0 => Some(1),
        1 => Some(50),
        2 => Some(100),
        _ => None,
    };
    Some(Frame {
        temperature,
        humidity,
        battery,
    })
}

/// The ID in an advertised name: `TP358S (A1B2)` -> `A1B2`.
///
/// macOS does not show programs the address of a Bluetooth device, only an
/// ID of its own, so there the sensor is known by the ID in its name. The
/// thermometers put the last two bytes of their address there, the same
/// four characters as on the display.
pub fn id_from_name(name: &str) -> Option<String> {
    let inner = name.trim_end().strip_suffix(')')?.rsplit_once('(')?.1;
    (inner.len() == 4 && inner.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| inner.to_ascii_uppercase())
}

/// The last two bytes of an address, as the thermometer shows them:
/// `02:00:00:00:A1:B2` -> `A1B2`.
pub fn short_id(address: &str) -> String {
    let hex: String = address.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    hex[hex.len().saturating_sub(4)..].to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(id: u16, data: &[u8]) -> HashMap<u16, Vec<u8>> {
        HashMap::from([(id, data.to_vec())])
    }

    #[test]
    fn real_frame_from_a_tp358s() {
        // Read with bluetoothctl from a TP358S on a balcony: 2.8 °C, 76 %.
        let f = decode(&one(0x1cc2, &[0x00, 0x4c, 0x22, 0x1b, 0x01])).unwrap();
        assert_eq!(
            f,
            Frame {
                temperature: 2.8,
                humidity: 76.0,
                battery: Some(100)
            }
        );
    }

    #[test]
    fn below_zero() {
        // -5.3 °C is -53 = 0xffcb: 0xcb is the ID's high byte, 0xff the data's first.
        let f = decode(&one(0xcb00, &[0xff, 0x3c, 0x00, 0x01])).unwrap();
        assert_eq!(f.temperature, -5.3);
        assert_eq!(f.humidity, 60.0);
        assert_eq!(f.battery, Some(1));
    }

    #[test]
    fn unusable_frames() {
        assert_eq!(decode(&HashMap::new()), None);
        let mut two = one(1, &[0, 0, 0, 0]);
        two.insert(2, vec![0, 0, 0, 0]);
        assert_eq!(decode(&two), None);
        assert_eq!(decode(&one(0x1cc2, &[0])), None);
        assert_eq!(decode(&one(0xff00, &[0xff, 0xff, 0x00, 0x00])), None);
    }

    #[test]
    fn names_and_ids() {
        assert!(is_thermometer("TP358S (A1B2)"));
        assert!(!is_thermometer("iPhone"));
        assert_eq!(short_id("02:00:00:00:A1:B2"), "A1B2");
        assert_eq!(short_id("02:00:00:00:e5:f6"), "E5F6");
        assert_eq!(id_from_name("TP358S (a1b2)").as_deref(), Some("A1B2"));
        assert_eq!(id_from_name("TP357 (C3D4) ").as_deref(), Some("C3D4"));
        assert_eq!(id_from_name("TP358S"), None);
        assert_eq!(id_from_name("TP358S (G7H8)"), None);
        assert_eq!(id_from_name("TP358S (A1B2C)"), None);
    }
}
