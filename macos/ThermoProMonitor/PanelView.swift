import SwiftUI

/// The selected room: its readings and the chart of its sensor (the page's
/// room panel, panelView and chartView).
struct PanelView: View {
    let panel: Panel
    let chart: Chart?
    @Binding var range: String

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                Text(panel.name).font(.headline)
                if let sensor = panel.sensor {
                    Text(sensor).font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                if let seen = panel.seen {
                    Text(panel.silent == true ? "silent, \(seen)" : seen)
                        .font(.caption)
                        .foregroundStyle(panel.silent == true ? Palette.warn : .secondary)
                }
            }
            if panel.sensor == nil {
                Text("No thermometer in this room.").foregroundStyle(.secondary)
            } else {
                readings
                if let chart {
                    Picker("Range", selection: $range) {
                        Text("Day").tag("86400")
                        Text("Week").tag("604800")
                        Text("Month").tag("2592000")
                        Text("All").tag("all")
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    ChartView(chart: chart)
                }
            }
        }
    }

    private var readings: some View {
        Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 4) {
            GridRow {
                big("thermometer.medium", panel.temperature.map { "\($0)°C" }, Palette.warm)
                big("drop", panel.humidity, Palette.cool)
            }
            if let delta = panel.delta {
                GridRow {
                    Label(delta.text, systemImage: delta.up ? "arrow.up" : "arrow.down")
                        .font(.caption).foregroundStyle(.secondary)
                        .gridCellColumns(2)
                }
            }
            GridRow {
                small("Feels", panel.feel)
                small("Dew point", panel.dewPoint)
            }
            GridRow {
                small("Water in air", panel.water)
                small("Battery", panel.battery.map { $0 == 1 ? "low" : "ok" })
            }
            if let bars = panel.signalBars {
                GridRow {
                    small("Signal", "\(bars) of 4" + (panel.rssi.map { ", \($0) dBm" } ?? ""))
                }
            }
        }
    }

    private func big(_ icon: String, _ value: String?, _ color: Color) -> some View {
        Label {
            Text(value ?? "–").font(.system(.title, design: .rounded).weight(.bold)).monospacedDigit()
        } icon: {
            Image(systemName: icon).foregroundStyle(color)
        }
    }

    private func small(_ label: String, _ value: String?) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(label).font(.caption2).foregroundStyle(.secondary)
            Text(value ?? "–").font(.callout)
        }
    }
}

/// Temperature, humidity and water in the air over the chosen range, each
/// on its own scale, as the page's chart draws them.
struct ChartView: View {
    let chart: Chart

    var body: some View {
        VStack(spacing: 2) {
            Canvas { ctx, size in
                line(&ctx, size, chart.humidity, chart.hl, chart.hh, Palette.cool, dash: false)
                if let (lo, hi) = range(chart.water) {
                    line(&ctx, size, chart.water, lo, hi, Palette.ok, dash: true)
                }
                line(&ctx, size, chart.temperature, chart.lo, chart.hi, Palette.warm, dash: false)
            }
            .frame(height: 90)
            .accessibilityLabel("Chart of temperature and humidity")
            HStack {
                Text(chart.min)
                Spacer()
                Text(chart.waterRange).foregroundStyle(Palette.ok)
                Spacer()
                Text(chart.max)
            }
            .font(.caption2)
            .foregroundStyle(.secondary)
        }
    }

    private func range(_ values: [Double?]) -> (Double, Double)? {
        let v = values.compactMap { $0 }
        guard let lo = v.min(), let hi = v.max() else { return nil }
        return hi - lo < 0.5 ? (lo - 0.25, hi + 0.25) : (lo, hi)
    }

    private func line(_ ctx: inout GraphicsContext, _ size: CGSize, _ values: [Double?], _ lo: Double, _ hi: Double, _ color: Color, dash: Bool) {
        let span = max(hi - lo, 0.0001)
        var p = Path()
        var started = false
        for (i, v) in values.enumerated() {
            guard let v else { started = false; continue }
            let pt = CGPoint(x: size.width * Double(i) / Double(max(chart.n - 1, 1)),
                             y: 4 + (size.height - 8) * (1 - (v - lo) / span))
            if started { p.addLine(to: pt) } else { p.move(to: pt); started = true }
        }
        ctx.stroke(p, with: .color(color), style: StrokeStyle(lineWidth: 1.8, lineCap: .round, lineJoin: .round, dash: dash ? [4, 3] : []))
    }
}
