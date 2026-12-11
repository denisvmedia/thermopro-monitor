import Foundation

/// What the app leaves for its widgets: the scene of now as the core wrote
/// it, and when each thermometer was heard. Only the app writes it.
struct WidgetData: Codable, Sendable {
    /// The core's scene, as JSON.
    var scene: String
    /// When each thermometer was last heard, in Unix seconds.
    var seen: [String: Double]
    /// The server the widgets may ask by themselves. Nil when the readings
    /// come over Bluetooth: a widget cannot listen.
    var server: String?
    var fahrenheit: Bool
    /// Widgets are a part of the full version. Without it there is no scene.
    var full = true

    static func locked(fahrenheit: Bool) -> WidgetData {
        WidgetData(scene: "", seen: [:], server: nil, fahrenheit: fahrenheit, full: false)
    }

    /// The folder the app and its widgets share. Nil in a build without
    /// signing.
    static let folder: URL? = (Bundle.main.object(forInfoDictionaryKey: "AppGroup") as? String)
        .flatMap { FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: $0) }

    private static var file: URL? { folder?.appendingPathComponent("widgets.json") }

    static func load() -> WidgetData? {
        file.flatMap { try? Data(contentsOf: $0) }.flatMap { try? JSONDecoder().decode(WidgetData.self, from: $0) }
    }

    func save() {
        guard let file = Self.file, let data = try? JSONEncoder().encode(self) else { return }
        // Lock screen widgets are drawn while the phone is locked.
        try? data.write(to: file, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }

    static func remove() {
        if let file { try? FileManager.default.removeItem(at: file) }
    }

    /// Asks the core for the same again.
    static func read(_ monitor: Monitor, server: String?, fahrenheit: Bool) throws -> WidgetData {
        struct Answer: Decodable {
            struct Sensor: Decodable {
                struct Reading: Decodable { let seen: Double }
                let sensor: String
                let reading: Reading?
            }
            let sensors: [Sensor]
        }
        let scene = try monitor.scene(viewJson: #"{"layer":"t","heat_cols":48,"chart":false,"fahrenheit":\#(fahrenheit)}"#)
        let a = try JSONDecoder().decode(Answer.self, from: Data(monitor.answer(path: "/api/sensors").utf8))
        let seen = a.sensors.compactMap { s in s.reading.map { (s.sensor, $0.seen) } }
        return WidgetData(scene: scene, seen: Dictionary(seen, uniquingKeysWith: max), server: server, fahrenheit: fahrenheit)
    }
}

/// The readings as a widget shows them.
struct WidgetState {
    let scene: PlanScene
    let seen: [String: Date]

    init?(_ data: WidgetData?) {
        guard let data, let scene = try? PlanScene.decode(data.scene) else { return nil }
        self.scene = scene
        seen = data.seen.mapValues { Date(timeIntervalSince1970: $0) }
    }

    /// A value to show large, with its name and when it was heard.
    struct Value {
        let name: String
        let temperature: String
        let humidity: String
        let dot: String?
        let heard: Date?
    }

    var inside: String { scene.top.first { $0.icon == "i-home" }?.value ?? "–" }
    /// Nil without a thermometer outside.
    var outside: String? { scene.top.first { $0.icon == "i-cloud" }.flatMap { $0.value == "–" ? nil : $0.value } }
    private var humidity: String { scene.top.first { $0.icon == "i-drop" }?.value ?? "–" }

    /// The newest reading of all.
    var heard: Date? { seen.values.max() }

    /// Thermometers by the names of their rooms.
    var thermometers: [(id: String, name: String)] {
        scene.pins.map { ($0.sensor, name($0)) }.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private func name(_ pin: Pin) -> String { scene.rooms.first { $0.id == pin.room }?.name ?? pin.sensor }

    /// One thermometer, or the inside average when `sensor` is nil. Nil
    /// when the thermometer is gone.
    func value(_ sensor: String?) -> Value? {
        guard let sensor else {
            return Value(name: "Inside", temperature: inside, humidity: humidity, dot: nil, heard: heard)
        }
        guard let pin = scene.pins.first(where: { $0.sensor == sensor }) else { return nil }
        return Value(name: name(pin), temperature: pin.text, humidity: pin.sub, dot: pin.dot, heard: seen[sensor])
    }
}
