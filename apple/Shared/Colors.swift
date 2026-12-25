import SwiftUI

// Colors. The heat scale and the dots are data: they keep the colors the
// scene gives, so the plan reads as on the web page. Everything else uses
// the system's colors and materials and follows the light or dark
// appearance.
enum Palette {
    static let warm = Color.orange
    static let cool = Color.blue
    static let water = Color.teal
    static let air = Color.purple
    static let ok = Color.green
    static let warn = Color.yellow
    static let bad = Color.red
    /// Walls and the outline: dark in both appearances, as on a paper plan.
    /// Walls and the flat's outline: graphite, softer than black.
    static let wall = Color(hex: "#3b4049")
    /// A room without readings.
    static let roomFill = Color(hex: "#1d2b3e")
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
        if let c = rgba(css) {
            self.init(.sRGB, red: c.r, green: c.g, blue: c.b, opacity: c.a)
        } else {
            self.init(hex: css.trimmingCharacters(in: .whitespaces))
        }
    }
}

/// The parts of a CSS `rgb(…)` or `rgba(…)` color, each 0...1; nil for
/// any other form.
func rgba(_ css: String) -> (r: Double, g: Double, b: Double, a: Double)? {
    let s = css.trimmingCharacters(in: .whitespaces)
    guard s.hasPrefix("rgba(") || s.hasPrefix("rgb(") else { return nil }
    let inner = s.drop(while: { $0 != "(" }).dropFirst().prefix(while: { $0 != ")" })
    let n = inner.split(separator: ",").map { Double($0.trimmingCharacters(in: .whitespaces)) ?? 0 }
    guard n.count >= 3 else { return nil }
    return (n[0] / 255, n[1] / 255, n[2] / 255, n.count > 3 ? n[3] : 1)
}

/// A tile's icon (the page's `i-…` symbols) as an SF Symbol and a system
/// color.
func tileStyle(_ icon: String) -> (symbol: String, color: Color) {
    switch icon {
    case "i-home": ("house.fill", .orange)
    case "i-cloud": ("cloud.sun.fill", .blue)
    case "i-drop": ("humidity.fill", .teal)
    case "i-co2": ("carbon.dioxide.cloud.fill", .purple)
    case "i-ac": ("air.conditioner.horizontal.fill", .cyan)
    case "i-bat": ("battery.25percent", .red)
    case "i-signal": ("dot.radiowaves.left.and.right", .green)
    default: ("circle.fill", .gray)
    }
}

extension Color {
    /// The same hue, darker and a little more saturated: for lines and
    /// dots on a light background.
    func deepened() -> Color {
        var h: CGFloat = 0, sat: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        #if os(macOS)
        let c = NSColor(self).usingColorSpace(.sRGB) ?? .gray
        #else
        let c = UIColor(self)
        #endif
        c.getHue(&h, saturation: &sat, brightness: &b, alpha: &a)
        return Color(hue: h, saturation: min(sat * 1.35 + 0.1, 1), brightness: b * 0.8, opacity: a)
    }
}
