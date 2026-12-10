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
    let top: [Tile]
    let legend: Legend
    let timeline: Timeline?
    let panel: Panel?
    let chart: HistoryData?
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
    let lo: Double
    let hi: Double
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
}

/// The history of the selected room's sensor, for its chart.
struct HistoryData: Decodable {
    let n: Int
    /// The span the slots cover, in Unix seconds.
    let from: Double
    let to: Double
    let temperature: [Double?]
    let humidity: [Double?]
    let water: [Double?]
    /// The same series smoothed, to draw the lines.
    let temperatureLine: [Double?]
    let humidityLine: [Double?]
    let waterLine: [Double?]
    let lo: Double
    let hi: Double
    let hl: Double
    let hh: Double
    let min: String
    let max: String
    let waterRange: String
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
