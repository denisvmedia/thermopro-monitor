import SwiftUI

// Colors. The heat scale and the dots are data: they keep the colors the
// scene gives, so the plan reads as on the web page. Everything else uses
// the system's colors and materials and follows the light or dark
// appearance.
enum Palette {
    static let warm = Color.orange
    static let cool = Color.blue
    static let water = Color.teal
    static let ok = Color.green
    static let warn = Color.yellow
    static let bad = Color.red
    /// Walls and the outline: dark in both appearances, as on a paper plan.
    static let wall = Color(hex: "#0b121b")
    /// A room without readings.
    static let roomFill = Color(.sRGB, red: 0.5, green: 0.55, blue: 0.62, opacity: 0.25)
}

extension Color {
    init(hex: String) {
        var s = hex.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") { s.removeFirst() }
        let v = UInt64(s, radix: 16) ?? 0
        self.init(.sRGB, red: Double((v >> 16) & 0xff) / 255, green: Double((v >> 8) & 0xff) / 255, blue: Double(v & 0xff) / 255)
    }

    /// A color as the scene writes it for data: "#rrggbb" or "rgba(r,g,b,a)".
    init(css: String) {
        let s = css.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("rgba(") || s.hasPrefix("rgb(") {
            let inner = s.drop(while: { $0 != "(" }).dropFirst().prefix(while: { $0 != ")" })
            let n = inner.split(separator: ",").map { Double($0.trimmingCharacters(in: .whitespaces)) ?? 0 }
            self.init(.sRGB, red: (n.first ?? 0) / 255, green: (n.count > 1 ? n[1] : 0) / 255, blue: (n.count > 2 ? n[2] : 0) / 255, opacity: n.count > 3 ? n[3] : 1)
        } else {
            self.init(hex: s)
        }
    }
}

/// A tile's icon (the page's `i-…` symbols) as an SF Symbol and a system
/// color.
func tileStyle(_ icon: String) -> (symbol: String, color: Color) {
    switch icon {
    case "i-home": ("house.fill", .orange)
    case "i-cloud": ("cloud.sun.fill", .blue)
    case "i-drop": ("humidity.fill", .teal)
    case "i-ac": ("air.conditioner.horizontal.fill", .cyan)
    case "i-bat": ("battery.25percent", .red)
    case "i-signal": ("dot.radiowaves.left.and.right", .green)
    default: ("circle.fill", .gray)
    }
}
