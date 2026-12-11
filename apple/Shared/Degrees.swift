import Foundation

/// The temperature scale the person reads. Everything is stored and
/// computed in degrees Celsius; only what is shown changes.
enum Degrees: String, CaseIterable, Identifiable {
    case celsius, fahrenheit

    var id: String { rawValue }
    var title: String { self == .celsius ? "°C" : "°F" }

    private static let key = "degrees"

    /// The chosen scale, or the one the system uses in this region.
    static var current: Degrees {
        get {
            if let s = UserDefaults.standard.string(forKey: key), let d = Degrees(rawValue: s) { return d }
            return UnitTemperature(forLocale: .current) == .fahrenheit ? .fahrenheit : .celsius
        }
        set { UserDefaults.standard.set(newValue.rawValue, forKey: key) }
    }

    /// Back to the system's scale.
    static func forget() { UserDefaults.standard.removeObject(forKey: key) }

    static func value(_ celsius: Double) -> Double { current == .fahrenheit ? celsius * 1.8 + 32 : celsius }

    /// How far two temperatures are apart.
    static func difference(_ celsius: Double) -> Double { current == .fahrenheit ? celsius * 1.8 : celsius }

    /// "21.6°"
    static func text(_ celsius: Double, digits: Int = 1) -> String { String(format: "%.\(digits)f°", value(celsius)) }
}
