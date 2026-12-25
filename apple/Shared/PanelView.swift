import SwiftUI

/// The selected room: its readings and the chart of its sensor (the page's
/// room panel, panelView and chartView), in the window's inspector.
struct PanelView: View {
    let panel: Panel
    let chart: ChartModel
    @Binding var range: String
    var scene: PlanScene?

    var body: some View {
        ScrollView { PanelContent(panel: panel, chart: chart, range: $range, scene: scene).padding(16) }
    }
}

struct PanelContent: View {
    let panel: Panel
    let chart: ChartModel
    @Binding var range: String
    /// False where the name already stands above.
    var titled = true
    /// With it the panel says how the room feels.
    var scene: PlanScene?

    var body: some View {
            VStack(alignment: .leading, spacing: 16) {
                if titled { header }
                if let scene, let room = scene.rooms.first(where: { $0.id == panel.room }), let comfort = room.comfort {
                    ComfortSummary(scene: scene, room: room.id, comfort: comfort).id(room.id)
                }
                if panel.sensor == nil {
                    ContentUnavailableView("No thermometer", systemImage: "sensor",
                                           description: Text("Place a thermometer in this room with Edit plan."))
                } else {
                    readings
                    Grid(horizontalSpacing: 10, verticalSpacing: 10) {
                        if let co2 = panel.co2 {
                            GridRow {
                                Fact(label: "CO₂", value: "\(co2.text), \(co2.feel)", symbol: "carbon.dioxide.cloud.fill", color: color(co2))
                                    .gridCellColumns(2)
                            }
                        }
                        GridRow {
                            Fact(label: "Dew point", value: panel.dewPoint, symbol: "drop.degreesign", color: .blue)
                            Fact(label: "Water in air", value: panel.water, symbol: "drop.fill", color: Palette.water)
                        }
                        GridRow {
                            Fact(label: "Battery", value: batteryText, symbol: Battery.symbol(panel.battery), color: Battery.color(panel.battery))
                            signal
                        }
                    }
                    HistoryChart(model: chart, range: $range)
                }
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
                    Text(Degrees.current.title).font(.title3).foregroundStyle(.secondary)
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

    private func color(_ co2: Panel.CO2) -> Color {
        switch co2.feel {
        case "fresh": Palette.ok
        case "stuffy": Palette.warn
        default: Palette.bad
        }
    }

    private var batteryText: String? {
        panel.battery.map(Battery.text)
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

/// How a battery level looks. The thermometers send three: low, half and
/// full.
enum Battery {
    static func text(_ level: Int) -> String { level <= 1 ? "Low" : "\(level)%" }

    static func symbol(_ level: Int?) -> String {
        switch level ?? 100 {
        case ...1: "battery.0percent"
        case ...25: "battery.25percent"
        case ...50: "battery.50percent"
        case ...75: "battery.75percent"
        default: "battery.100percent"
        }
    }

    static func color(_ level: Int?) -> Color {
        switch level ?? 100 {
        case ...1: Palette.bad
        case ...50: Palette.warn
        default: Palette.ok
        }
    }
}
