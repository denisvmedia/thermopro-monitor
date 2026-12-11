import SwiftUI

extension Legend {
    /// The color of a value on this scale, as the page colors the timeline.
    func color(_ v: Double) -> Color {
        let c = rgb(v)
        return Color(.sRGB, red: c.0, green: c.1, blue: c.2)
    }

    /// The same color as red, green and blue from 0 to 1.
    func rgb(_ v: Double) -> (Double, Double, Double) {
        func number(_ s: String) -> Double { Double(s.filter { "-0123456789.".contains($0) }) ?? 0 }
        let lo = number(min), hi = number(max)
        let pos = (v - lo) / Swift.max(hi - lo, 0.0001) * 100
        guard let first = stops.first, let last = stops.last else { return (0.5, 0.5, 0.5) }
        if pos <= first.at { return hex(first.color) }
        for (a, b) in zip(stops, stops.dropFirst()) where pos <= b.at {
            let k = (pos - a.at) / Swift.max(b.at - a.at, 0.0001)
            let (ca, cb) = (hex(a.color), hex(b.color))
            return (ca.0 + (cb.0 - ca.0) * k, ca.1 + (cb.1 - ca.1) * k, ca.2 + (cb.2 - ca.2) * k)
        }
        return hex(last.color)
    }

    private func hex(_ hex: String) -> (Double, Double, Double) {
        let v = UInt64(hex.dropFirst(), radix: 16) ?? 0
        return (Double((v >> 16) & 0xff) / 255, Double((v >> 8) & 0xff) / 255, Double(v & 0xff) / 255)
    }
}
