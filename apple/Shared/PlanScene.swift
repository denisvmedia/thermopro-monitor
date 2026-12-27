import Foundation

// The scene the Rust core builds (core/src/view.rs, `Scene`). It is the
// same scene the parity tests compare with the web page, so drawing it as
// it is keeps the app and the page alike.

struct PlanScene: Decodable {
    let title: String
    let status: String
    let layer: String
    let auto: Bool
    let viewBox: [Double]
    let outline: [[Double]]
    let rooms: [Room]
    let heat: Heat
    let pins: [Pin]
    let airConditioners: [AirConditioner]
    /// What to do in the whole home.
    let tips: HomeTips
    /// How it is outside and what to wear, with a weather service.
    let outdoor: Outdoor?
    let top: [Tile]
    let legend: Legend
    let timeline: Timeline?
    let panel: Panel?
    /// All thermometers with readings, when the free version's limit is on.
    let thermometers: [Listed]?

    struct Listed: Decodable, Identifiable {
        let id: String
        let name: String
        let shown: Bool
    }
}

struct Room: Decodable, Identifiable {
    let id: String
    let name: String
    let points: [[Double]]
    let label: [Double]
    let labelAngle: Double
    let small: Bool
    let outside: Bool
    let selected: Bool
    /// How the room feels; none outside and without a plan.
    let comfort: Comfort?
}

/// What a face shows: a room or the outside.
protocol Feeling {
    /// "good", "fair", "poor", or "unknown" without a reading.
    var level: String { get }
    var title: String { get }
    var factors: [Factor] { get }
}

struct Outdoor: Decodable, Feeling {
    let level: String
    let title: String
    let value: String
    /// What it feels like, wind, rain and sun, in this order.
    let factors: [Factor]
    let wear: [Tip]
    /// The name of the picture of a girl and a boy dressed like this.
    let figure: String?
    /// Where the temperature is from, or why there is no forecast.
    let note: String
    let credit: Credit?

    struct Credit: Decodable {
        let text: String
        let link: String
        let license: String
        let licenseLink: String
    }
}

struct Comfort: Decodable, Feeling {
    /// "good", "fair", "poor", or "unknown" without a reading.
    let level: String
    let title: String
    /// Temperature, humidity and CO₂, in this order.
    let factors: [Factor]
    /// The most important first.
    let tips: [Tip]
    let needs: [Need]
    /// Where the badge goes; none for a small room without a sensor.
    let at: [Double]?
}

struct Factor: Decodable, Identifiable {
    var id: String { kind }
    let kind: String
    let icon: String
    let name: String
    /// "ok", "warn", "bad", or "none" without a value.
    let state: String
    let value: String
    let feel: String
    /// Where the value and the fine range are on the bar, in percent.
    let mark: Double?
    let from: Double
    let to: Double
}

struct Tip: Decodable, Identifiable {
    var id: String { act }
    let act: String
    let icon: String
    let title: String
    let text: String
    let urgent: Bool
    /// About heat, for the color.
    let warm: Bool
    /// Only in the home's list.
    let rooms: [String]?
}

/// A sensor to add or to check.
struct Need: Decodable, Identifiable {
    var id: String { kind }
    let kind: String
    let icon: String
    let title: String
    let text: String
    let rooms: [String]?
}

struct HomeTips: Decodable {
    let tips: [Tip]
    let needs: [Need]
    var isEmpty: Bool { tips.isEmpty && needs.isEmpty }
}

struct Heat: Decodable {
    let cols: Int
    let rows: Int
    let cells: [HeatCell?]
}

struct HeatCell: Decodable {
    let room: String
    let v: Double
    let alpha: Double
    let color: String
}

struct Pin: Decodable, Identifiable {
    var id: String { sensor }
    let sensor: String
    let room: String?
    let at: [Double]
    let text: String
    let sub: String
    let dot: String
    let stale: Bool
    let lowBattery: Bool
    let battery: Double?
    /// Only from an air monitor.
    let co2: String?
    let title: String
}

struct AirConditioner: Decodable, Identifiable {
    var id: String { name }
    let name: String
    let room: String?
    let at: [Double]
    let angle: Double
    let on: Bool
    let past: Bool
    let cool: Bool
    let title: String
}

struct Tile: Decodable, Identifiable {
    var id: String { label }
    let icon: String
    let background: String
    let color: String
    let value: String
    let label: String
}

struct Legend: Decodable {
    let min: String
    let max: String
    let stops: [Stop]

    struct Stop: Decodable {
        let at: Double
        let color: String
        init(from decoder: Decoder) throws {
            var c = try decoder.unkeyedContainer()
            at = try c.decode(Double.self)
            color = try c.decode(String.self)
        }
    }
}

struct Timeline: Decodable {
    let n: Int
    /// The start of the first step and the step, in seconds.
    let from: Double
    let step: Double
    let idx: Int
    let live: Bool
    let series: [Double?]
    // The core sends null bounds when the period has no indoor readings.
    private let lo: Double?
    private let hi: Double?

    var bounds: ClosedRange<Double>? {
        guard let lo, let hi, lo <= hi else { return nil }
        return lo...hi
    }
}

struct Panel: Decodable {
    struct Delta: Decodable {
        let up: Bool
        let text: String
    }
    let room: String?
    let name: String
    let sensor: String?
    let airConditioners: [String]
    let silent: Bool?
    let seen: String?
    let temperature: String?
    let humidity: String?
    let feel: String?
    let delta: Delta?
    let battery: Int?
    let signalBars: Int?
    let rssi: Int?
    let dewPoint: String?
    let water: String?
    struct CO2: Decodable {
        let text: String
        /// "fresh", "stuffy" or "bad".
        let feel: String
    }
    /// Only from an air monitor.
    let co2: CO2?
}

/// What can be chosen on the plan.
enum Device: Hashable {
    case sensor(String)
    case ac(String)
}

extension PlanScene {
    static func decode(_ json: String) throws -> PlanScene {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return try d.decode(PlanScene.self, from: Data(json.utf8))
    }
}

/// The periods to look at, for the timeline and the chart, as on the page.
let periods: [(value: String, label: String)] = [
    ("21600", "6 hours"), ("43200", "12 hours"), ("86400", "1 day"), ("604800", "7 days"),
    ("2592000", "30 days"), ("7776000", "3 months"), ("15552000", "6 months"),
    ("31536000", "1 year"), ("all", "All data"),
]
