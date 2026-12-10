import SwiftUI

/// The selected room: its readings and the chart of its sensor (the page's
/// room panel, panelView and chartView), in the window's inspector.
struct PanelView: View {
    let panel: Panel
    let chart: ChartModel
    @Binding var range: String

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                header
                if panel.sensor == nil {
                    ContentUnavailableView("No thermometer", systemImage: "sensor",
                                           description: Text("Place a thermometer in this room with Edit Plan."))
                } else {
                    readings
                    Grid(horizontalSpacing: 10, verticalSpacing: 10) {
                        GridRow {
                            Fact(label: "Dew point", value: panel.dewPoint, symbol: "drop.degreesign", color: .blue)
                            Fact(label: "Water in air", value: panel.water, symbol: "drop.fill", color: Palette.water)
                        }
                        GridRow {
                            Fact(label: "Battery", value: batteryText, symbol: batterySymbol, color: batteryColor)
                            signal
                        }
                    }
                    HistoryChart(model: chart, range: $range)
                }
            }
            .padding(16)
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(panel.name).font(.title2.weight(.semibold))
            if let sensor = panel.sensor {
                HStack(spacing: 4) {
                    Image(systemName: panel.silent == true ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                        .foregroundStyle(panel.silent == true ? Palette.warn : Palette.ok)
                    Text([sensor, panel.silent == true ? "silent" : nil, panel.seen].compactMap { $0 }.joined(separator: ", "))
                }
                .font(.callout)
                .foregroundStyle(.secondary)
            }
        }
    }

    private var readings: some View {
        HStack(alignment: .center) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .firstTextBaseline, spacing: 2) {
                    Text(panel.temperature ?? "–")
                        .font(.system(size: 44, weight: .semibold, design: .rounded))
                        .monospacedDigit()
                        .contentTransition(.numericText())
                    Text("°C").font(.title3).foregroundStyle(.secondary)
                }
                if let delta = panel.delta {
                    Label(delta.text, systemImage: delta.up ? "arrow.up.right" : "arrow.down.right")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            }
            Spacer()
            Gauge(value: humidity ?? 0, in: 0...100) {
                Image(systemName: "humidity")
            } currentValueLabel: {
                Text(panel.humidity ?? "–").monospacedDigit()
            }
            .gaugeStyle(.accessoryCircular)
            .tint(Gradient(colors: [.orange, .green, .green, .blue]))
            .scaleEffect(1.25)
            .frame(width: 70, height: 70)
            .help(panel.feel.map { "Humidity: \($0)" } ?? "Humidity")
        }
        .animation(.snappy, value: panel.temperature)
    }

    private var humidity: Double? {
        Double(panel.humidity?.filter { $0.isNumber || $0 == "." } ?? "")
    }

    private var batteryText: String? {
        panel.battery.map { $0 <= 1 ? "Low" : "\($0)%" }
    }

    private var batterySymbol: String {
        switch panel.battery ?? 100 {
        case ...1: "battery.0percent"
        case ...25: "battery.25percent"
        case ...50: "battery.50percent"
        case ...75: "battery.75percent"
        default: "battery.100percent"
        }
    }

    private var batteryColor: Color {
        switch panel.battery ?? 100 {
        case ...1: Palette.bad
        case ...50: Palette.warn
        default: Palette.ok
        }
    }

    private var signal: some View {
        let bars = Double(panel.signalBars ?? 0)
        return Fact(label: "Signal", value: panel.rssi.map { "\($0) dBm" }, symbol: "cellularbars", color: .blue, variable: bars / 4)
    }
}

/// One labeled value with a symbol.
struct Fact: View {
    let label: String
    let value: String?
    let symbol: String
    let color: Color
    var variable: Double?

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: symbol, variableValue: variable)
                .font(.title3)
                .foregroundStyle(color)
                .frame(width: 26)
            VStack(alignment: .leading, spacing: 0) {
                Text(label).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                Text(value ?? "–").font(.body.weight(.medium)).monospacedDigit()
                    .lineLimit(1).minimumScaleFactor(0.8)
            }
            Spacer(minLength: 0)
        }
        .padding(10)
        .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}
