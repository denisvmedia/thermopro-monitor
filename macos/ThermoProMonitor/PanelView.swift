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
/// The sensor's history as two charts on their own scales: temperature in
/// degrees, humidity in percent with the water in the air as a dashed line
/// on the same scale. A smooth line with a soft fill, as weather apps draw
/// a day.
struct HistoryChart: View {
    let chart: HistoryData
    @Binding var range: String
    /// In the chart window: tall charts with a time axis and a hover tip.
    var big = false
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("History").font(.headline)
                Spacer()
                Picker("Range", selection: $range) {
                    ForEach(periods, id: \.value) { Text($0.label).tag($0.value) }
                }
                .pickerStyle(.menu)
                .labelsHidden()
                .fixedSize()
                if !big {
                    Button {
                        openWindow(id: ChartWindow.id)
                    } label: {
                        Image(systemName: "arrow.up.left.and.arrow.down.right")
                    }
                    .buttonStyle(.borderless)
                    .help("Open the chart in a window of its own")
                }
            }
            Series(title: "Temperature", symbol: "thermometer.medium", color: Palette.warm, unit: "°",
                   values: chart.temperature, line: chart.temperatureLine, lo: chart.lo, hi: chart.hi, pad: 0.5,
                   span: big ? (chart.from, chart.to) : nil)
            Series(title: "Humidity", symbol: "humidity.fill", color: Palette.cool, unit: "%",
                   values: chart.humidity, line: chart.humidityLine, lo: chart.hl, hi: chart.hh, pad: 3, dashed: chart.waterLine,
                   span: big ? (chart.from, chart.to) : nil)
            HStack(spacing: 6) {
                Rectangle().fill(Palette.water).frame(width: 14, height: 2)
                    .mask(HStack(spacing: 2) { ForEach(0..<3) { _ in Rectangle() } })
                Text("Water in air \(chart.waterRange.replacingOccurrences(of: "water ", with: ""))")
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .graphite()
    }
}

/// One chart of the history.
private struct Series: View {
    let title: String
    let symbol: String
    let color: Color
    let unit: String
    /// The readings, for the number above the chart.
    let values: [Double?]
    /// The smoothed series the chart draws.
    let line: [Double?]
    let lo: Double
    let hi: Double
    let pad: Double
    var dashed: [Double?] = []
    /// From and to, in Unix seconds: a big chart, with a time axis and a
    /// hover tip.
    var span: (Double, Double)?
    @State private var hover: Int?

    private struct P: Identifiable {
        let id: Int
        let v: Double
    }

    private func points(_ a: [Double?]) -> [P] { a.enumerated().compactMap { i, v in v.map { P(id: i, v: $0) } } }
    private var domain: ClosedRange<Double> {
        let all = (values + line + dashed).compactMap { $0 }
        let a = Swift.min(lo, all.min() ?? lo), b = Swift.max(hi, all.max() ?? hi)
        return (a - pad)...(b + pad)
    }
    private func text(_ v: Double) -> String { unit == "°" ? String(format: "%.1f°", v) : "\(Int(v.rounded()))%" }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Label(title, systemImage: symbol)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(.primary)
                    .labelStyle(TintedIcon(color: color))
                Spacer()
                if let last = values.last(where: { $0 != nil }) ?? nil {
                    Text(text(last)).font(.subheadline.weight(.bold)).monospacedDigit()
                }
            }
            Chart {
                ForEach(points(line)) { p in
                    AreaMark(x: .value("Time", p.id), yStart: .value("Base", domain.lowerBound), yEnd: .value(title, p.v))
                        .foregroundStyle(LinearGradient(colors: [color.opacity(0.32), color.opacity(0.02)], startPoint: .top, endPoint: .bottom))
                        .interpolationMethod(.catmullRom)
                    LineMark(x: .value("Time", p.id), y: .value(title, p.v), series: .value("Series", "main"))
                        .foregroundStyle(color)
                        .lineStyle(StrokeStyle(lineWidth: 2.5, lineCap: .round, lineJoin: .round))
                        .interpolationMethod(.catmullRom)
                }
                ForEach(points(dashed)) { p in
                    LineMark(x: .value("Time", p.id), y: .value(title, p.v), series: .value("Series", "water"))
                        .foregroundStyle(Palette.water)
                        .lineStyle(StrokeStyle(lineWidth: 1.8, lineCap: .round, dash: [4, 3]))
                        .interpolationMethod(.catmullRom)
                }
                // The reading under the pointer, in a big chart: the nearest
                // slot with a reading, its real value and its time.
                if span != nil, let h = hover, let k = nearest(h), let v = values[k] {
                    RuleMark(x: .value("Pointer", k))
                        .foregroundStyle(.secondary.opacity(0.5))
                        .lineStyle(StrokeStyle(lineWidth: 1))
                        .annotation(position: .top, spacing: 2, overflowResolution: .init(x: .fit(to: .chart), y: .disabled)) {
                            Text("\(time(k))  \(text(v))")
                                .font(.caption.weight(.semibold))
                                .monospacedDigit()
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(.regularMaterial, in: Capsule())
                        }
                    PointMark(x: .value("Pointer", k), y: .value(title, line.indices.contains(k) ? (line[k] ?? v) : v))
                        .foregroundStyle(color)
                        .symbolSize(50)
                }
            }
            .chartXAxis {
                if span != nil {
                    AxisMarks(values: .automatic(desiredCount: 8)) { v in
                        AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5)).foregroundStyle(.quaternary)
                        AxisValueLabel { if let i = v.as(Int.self) { Text(time(i)) } }
                    }
                }
            }
            .chartXSelection(value: $hover)
            .chartYScale(domain: domain)
            .chartYAxis {
                AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { v in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5)).foregroundStyle(.quaternary)
                    AxisValueLabel {
                        if let d = v.as(Double.self) { Text(unit == "°" ? "\(Int(d.rounded()))°" : "\(Int(d.rounded()))%") }
                    }
                }
            }
            .frame(minHeight: 96, maxHeight: span == nil ? 96 : .infinity)
        }
    }

    private func nearest(_ i: Int) -> Int? {
        for d in 0..<values.count {
            if values.indices.contains(i - d), values[i - d] != nil { return i - d }
            if values.indices.contains(i + d), values[i + d] != nil { return i + d }
        }
        return nil
    }

    /// The middle of slot `i` as a time of day, or a date on long spans.
    private func time(_ i: Int) -> String {
        guard let (from, to) = span, !values.isEmpty else { return "" }
        let t = from + (to - from) * (Double(i) + 0.5) / Double(values.count)
        let d = Date(timeIntervalSince1970: t)
        return to - from > 2 * 86_400
            ? d.formatted(.dateTime.month(.abbreviated).day().hour())
            : d.formatted(date: .omitted, time: .shortened)
    }
}

/// A label whose icon has its own color.
private struct TintedIcon: LabelStyle {
    let color: Color
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 6) {
            configuration.icon.foregroundStyle(color)
            configuration.title
        }
    }
}
