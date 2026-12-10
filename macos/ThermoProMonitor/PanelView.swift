import Charts
import SwiftUI

/// The selected room: its readings and the chart of its sensor (the page's
/// room panel, panelView and chartView), in the window's inspector.
struct PanelView: View {
    let panel: Panel
    let chart: HistoryData?
    @Binding var range: String

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                header
                if panel.sensor == nil {
                    ContentUnavailableView("No thermometer", systemImage: "sensor",
                                           description: Text("Place a thermometer in this room in the web page's layout editor."))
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
                    if let chart {
                        HistoryChart(chart: chart, range: $range)
                    }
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

/// Temperature, humidity and water in the air over the chosen range. Each
/// has its own scale, as on the page's chart, so the chart shows their
/// shapes: the values are under the chart.
struct HistoryChart: View {
    let chart: HistoryData
    @Binding var range: String

    private struct Point: Identifiable {
        let id: String
        let series: String
        let i: Int
        let y: Double
    }

    private var points: [Point] {
        func scaled(_ name: String, _ values: [Double?], _ lo: Double, _ hi: Double) -> [Point] {
            let span = max(hi - lo, 0.0001)
            return values.enumerated().compactMap { i, v in
                v.map { Point(id: "\(name)\(i)", series: name, i: i, y: ($0 - lo) / span) }
            }
        }
        let water = chart.water.compactMap { $0 }
        let (wl, wh) = (water.min() ?? 0, water.max() ?? 1)
        return scaled("Humidity", chart.humidity, chart.hl, chart.hh)
            + scaled("Water in air", chart.water, wh - wl < 0.5 ? wl - 0.25 : wl, wh - wl < 0.5 ? wh + 0.25 : wh)
            + scaled("Temperature", chart.temperature, chart.lo, chart.hi)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("History").font(.headline)
                Spacer()
                Picker("Range", selection: $range) {
                    ForEach(periods, id: \.value) { Text($0.label).tag($0.value) }
                }
                .pickerStyle(.menu)
                .labelsHidden()
                .fixedSize()
            }
            Chart(points) { p in
                if p.series == "Temperature" {
                    AreaMark(x: .value("Time", p.i), yStart: .value("Base", 0), yEnd: .value("Level", p.y))
                        .foregroundStyle(LinearGradient(colors: [Palette.warm.opacity(0.35), Palette.warm.opacity(0)],
                                                        startPoint: .top, endPoint: .bottom))
                        .interpolationMethod(.catmullRom)
                }
                LineMark(x: .value("Time", p.i), y: .value("Level", p.y), series: .value("Series", p.series))
                    .foregroundStyle(by: .value("Series", p.series))
                    .lineStyle(StrokeStyle(lineWidth: p.series == "Temperature" ? 2.2 : 1.6, lineCap: .round,
                                           dash: p.series == "Water in air" ? [4, 3] : []))
                    .interpolationMethod(.catmullRom)
                PointMark(x: .value("Time", p.i), y: .value("Level", p.y))
                    .foregroundStyle(by: .value("Series", p.series))
                    .symbolSize(p.series == "Temperature" ? 9 : 5)
            }
            .chartForegroundStyleScale([
                "Temperature": Palette.warm,
                "Humidity": Palette.cool,
                "Water in air": Palette.water,
            ])
            .chartXAxis(.hidden)
            .chartYAxis {
                // The series are scaled to one height, so only the grid
                // lines are drawn, without values.
                AxisMarks(values: [0, 0.5, 1]) { _ in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5)).foregroundStyle(.quaternary)
                }
            }
            .chartYScale(domain: -0.05...1.08)
            .chartLegend(position: .top, alignment: .leading)
            .frame(height: 180)
            HStack {
                Label(chart.min, systemImage: "arrow.down").foregroundStyle(.secondary)
                Spacer()
                Text(chart.waterRange).foregroundStyle(Palette.water)
                Spacer()
                Label(chart.max, systemImage: "arrow.up").foregroundStyle(.secondary)
            }
            .font(.caption)
            .monospacedDigit()
        }
        .graphite()
    }
}
