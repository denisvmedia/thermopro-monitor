import SwiftUI

// The page's colors (web/index.html, :root) and its CSS color strings.
enum Palette {
    static let bg = Color(hex: "#0e1622")
    static let panel = Color(hex: "#152131")
    static let panel2 = Color(hex: "#1b2a3d")
    static let line = Color(hex: "#263a52")
    static let ink = Color(hex: "#eaf1fb")
    static let muted = Color(hex: "#8ea3bd")
    static let dim = Color(hex: "#5b7089")
    static let warm = Color(hex: "#ff8a4c")
    static let cool = Color(hex: "#5cc8ff")
    static let ok = Color(hex: "#6fe0b0")
    static let warn = Color(hex: "#ffcf5a")
    static let bad = Color(hex: "#ff5d6c")
    static let roomFill = Color(hex: "#1d2b3e")
    static let wall = Color(hex: "#0b121b")
}

extension Color {
    init(hex: String) {
        var s = hex.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") { s.removeFirst() }
        let v = UInt64(s, radix: 16) ?? 0
        self.init(.sRGB, red: Double((v >> 16) & 0xff) / 255, green: Double((v >> 8) & 0xff) / 255, blue: Double(v & 0xff) / 255)
    }

    /// A color as the scene writes it: "#rrggbb", "rgba(r,g,b,a)" or one of
    /// the page's variables, "var(--warm)".
    init(css: String) {
        let s = css.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") {
            self.init(hex: s)
        } else if s.hasPrefix("rgba(") || s.hasPrefix("rgb(") {
            let inner = s.drop(while: { $0 != "(" }).dropFirst().prefix(while: { $0 != ")" })
            let n = inner.split(separator: ",").map { Double($0.trimmingCharacters(in: .whitespaces)) ?? 0 }
            self.init(.sRGB, red: (n.first ?? 0) / 255, green: (n.count > 1 ? n[1] : 0) / 255, blue: (n.count > 2 ? n[2] : 0) / 255, opacity: n.count > 3 ? n[3] : 1)
        } else {
            switch s {
            case "var(--warm)": self = Palette.warm
            case "var(--cool)": self = Palette.cool
            case "var(--ok)": self = Palette.ok
            case "var(--warn)": self = Palette.warn
            case "var(--bad)": self = Palette.bad
            case "var(--muted)": self = Palette.muted
            default: self = Palette.ink
            }
        }
    }
}

/// The page's icons (web/index.html, the `i-…` symbols) as SF Symbols.
func symbol(_ icon: String) -> String {
    switch icon {
    case "i-home": "house"
    case "i-cloud": "cloud"
    case "i-therm": "thermometer.medium"
    case "i-drop": "drop"
    case "i-bolt": "bolt"
    case "i-ac": "air.conditioner.horizontal"
    case "i-bat": "battery.25percent"
    case "i-signal": "antenna.radiowaves.left.and.right"
    default: "circle"
    }
}
