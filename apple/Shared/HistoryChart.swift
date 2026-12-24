import SwiftUI

/// The sensor's history as two plots on their own scales: temperature in
/// degrees, humidity in percent with the water in the air as a dashed line
/// on the same scale. An air monitor has a third plot for its CO₂. They share
/// the time, the mouse or the fingers, and the moment under them (see
/// `ChartModel`).
struct HistoryChart: View {
    let model: ChartModel
    @Binding var range: String
    /// In the large chart: tall plots, and fields for any span of time.
    var big = false
    /// Off for a picture without a window, which cannot draw AppKit views.
    var mouse = true
    @Environment(Store.self) private var store
    @State private var pointer: CGPoint?
    @State private var from = Date()
    @State private var to = Date()
    /// The person is typing a span: it is not replaced by the one on screen.
    @State private var typing = false
    @State private var thermometerStatus: ThermometerStatus?
    @State private var clockUpdating = false
    @State private var clockNotice: (sensor: String, message: String)?

    #if os(macOS)
    @Environment(\.scenePhase) private var scenePhase
    private var reportsHistoryView: Bool {
        mouse && !store.demo && scenePhase == .active && big == store.chartOpen
    }
    #endif

    private struct ThermometerStatus: Decodable {
        let history: String?
        let historySupported: Bool?
        let canSetClock: Bool?
    }

    #if os(iOS)
    /// A phone on its side has room for the plots only.
    @Environment(\.verticalSizeClass) private var vertical
    private var low: Bool { big && vertical == .compact }
    #else
    private let low = false
    #endif

    private var temperature: Bool { !model.hidden.contains(.temperature) }
    private var humidity: Bool { !model.hidden.contains(.humidity) }
    private var water: Bool { !model.hidden.contains(.water) }
    private var co2: Bool { model.data?.co2 != nil && !model.hidden.contains(.co2) }

    var body: some View {
        VStack(alignment: .leading, spacing: low ? 6 : 12) {
            header
            plots
            legend
            thermometerControls
            if big, !low {
                Text(ChartInput.hint)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .graphite()
        .onAppear { model.appeared(big: big) }
        .onDisappear { model.disappeared(big: big) }
        #if os(macOS)
        .onChange(of: reportsHistoryView, initial: true) { _, active in
            model.reportHistoryView(active, big: big)
        }
        .onDisappear { model.reportHistoryView(false, big: big) }
        .task(id: reportsHistoryView) {
            guard reportsHistoryView else { return }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(5))
                if !Task.isCancelled { model.refreshRecovery() }
            }
        }
        #endif
        .task(id: model.sensor) {
            thermometerStatus = nil
            guard mouse, let sensor = model.sensor else { return }
            while !Task.isCancelled {
                let remote = store.source != .local
                if let monitor = store.monitor {
                    let json = await Task.detached { monitor.thermometerStatus(sensor: sensor) }.value
                    guard !Task.isCancelled else { return }
                    thermometerStatus = try? JSONDecoder().decode(ThermometerStatus.self, from: Data(json.utf8))
                }
                try? await Task.sleep(for: .seconds(remote ? 3 : 1))
            }
        }
    }

    @ViewBuilder private var thermometerControls: some View {
        #if os(macOS)
        if reportsHistoryView, let recovery = model.recovery {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if ["reading", "saving"].contains(recovery.phase) || model.syncing {
                    ProgressView().controlSize(.small)
                }
                Text(model.syncMessage ?? recovery.message)
                    .font(.caption).foregroundStyle(.secondary)
                    .accessibilityAddTraits(.updatesFrequently)
                if recovery.manual {
                    Spacer(minLength: 0)
                    Button("Sync history") { model.syncHistory() }
                        .controlSize(.small)
                        .disabled(!model.canSync)
                        .help("Read missed measurements for this thermometer and time range")
                }
            }
        } else {
            thermometerProgress
        }
        #else
        thermometerProgress
        #endif
        clockControls
    }

    @ViewBuilder private var thermometerProgress: some View {
        if thermometerStatus?.history == "reading" {
            HStack(spacing: 6) {
                ProgressView().controlSize(.small)
                Text("Reading history from the thermometer…")
            }
            .font(.caption).foregroundStyle(.secondary)
        } else if thermometerStatus?.history == "waiting" {
            Text("Waiting to recover thermometer history…")
                .font(.caption).foregroundStyle(.secondary)
        } else if thermometerStatus?.historySupported == false {
            Text("HeatPlan can’t recover missed readings from this thermometer.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    @ViewBuilder private var clockControls: some View {
        if let sensor = model.sensor, let monitor = store.monitor,
           store.source == .local, !store.demo, !store.syncThermometerClocks,
           thermometerStatus?.canSetClock == true {
            Button("Set thermometer clock") {
                clockUpdating = true
                clockNotice = nil
                Task {
                    defer { clockUpdating = false }
                    do {
                        try await Task.detached { try monitor.setThermometerClock(sensor: sensor) }.value
                        clockNotice = (sensor, "Clock update sent.")
                    } catch {
                        clockNotice = (sensor, error.localizedDescription)
                    }
                }
            }
            .controlSize(.small)
            .disabled(clockUpdating)
            .accessibilityHint("Use this device’s local time for the selected thermometer")
            if clockUpdating {
                Text("Sending clock update…").font(.caption).foregroundStyle(.secondary)
            } else if let notice = clockNotice, notice.sensor == sensor {
                Text(notice.message).font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    // MARK: The header

    #if os(macOS)
    private var header: some View {
        HStack(spacing: 8) {
            Text("History").font(.headline)
            Spacer()
            if model.zoomed {
                Button("Reset zoom") { model.resetZoom() }
                    .controlSize(.small)
                    .help("Back to the chosen range; a double-click steps back once")
            }
            if big { spanFields }
            Picker("Range", selection: Binding(get: { model.zoomed ? "" : range }, set: { if !$0.isEmpty { range = $0 } })) {
                if model.zoomed { Text("Zoomed").tag("") }
                ForEach(periods, id: \.value) { Text($0.label).tag($0.value) }
            }
            .pickerStyle(.menu)
            .labelsHidden()
            .fixedSize()
            if !big {
                Button {
                    store.chartOpen = true
                } label: {
                    Image(systemName: "arrow.up.left.and.arrow.down.right")
                }
                .buttonStyle(.borderless)
                .help("Show the chart large")
            }
        }
    }
    #else
    /// The periods under a finger, side by side.
    private static let short: [(value: String, label: String)] = [
        ("86400", "Day"), ("604800", "Week"), ("2592000", "Month"), ("31536000", "Year"), ("all", "All"),
    ]

    private var header: some View {
        HStack(spacing: 10) {
            // Letters where the words do not fit, as beside the plan on a
            // phone on its side.
            ViewThatFits(in: .horizontal) {
                ranges(short: false)
                ranges(short: true)
            }
            .frame(maxWidth: .infinity)
            if model.zoomed {
                Button("Reset") { model.resetZoom() }
                    .buttonStyle(.bordered)
                    .frame(minHeight: 44)
                    .accessibilityHint("Back to the chosen range")
            }
            if !big {
                Button {
                    store.chartOpen = true
                } label: {
                    Image(systemName: "arrow.up.left.and.arrow.down.right")
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Show the chart large")
            }
        }
    }

    private func ranges(short: Bool) -> some View {
        Picker("Range", selection: Binding(get: { model.zoomed ? "" : range }, set: { if !$0.isEmpty { range = $0 } })) {
            ForEach(Self.short, id: \.value) { r in
                Text(short && r.value != "all" ? String(r.label.prefix(1)) : r.label).accessibilityLabel(r.label).tag(r.value)
            }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
    }
    #endif

    private var spanFields: some View {
        HStack(spacing: 4) {
            DatePicker("From", selection: Binding(get: { from }, set: { from = $0; typing = true }))
            Text("–").foregroundStyle(.secondary)
            DatePicker("To", selection: Binding(get: { to }, set: { to = $0; typing = true }))
            Button("Show") {
                typing = false
                model.zoom(to: TimeSpan(from: from.timeIntervalSince1970, to: to.timeIntervalSince1970))
            }
            .disabled(from >= to)
        }
        .labelsHidden()
        .datePickerStyle(.compact)
        .controlSize(.small)
        .onChange(of: model.zoomedSpan) { typing = false; followSpan() }
        .onChange(of: model.fitted, initial: true) { followSpan() }
    }

    private func followSpan() {
        guard !typing else { return }
        from = Date(timeIntervalSince1970: model.fitted.from)
        to = Date(timeIntervalSince1970: model.fitted.to)
    }

    // MARK: The plots

    private var plots: some View {
        VStack(alignment: .leading, spacing: 10) {
            // With every series hidden, an empty grid stays to scroll on.
            let lower = humidity || water
            if temperature || !lower && !co2 {
                Plot(model: model, title: "Temperature", symbol: "thermometer.medium", color: Palette.warm, unit: "°",
                     value: \.temperature, scale: model.extent(\.low, \.high, \.temperatureLine), pad: 0.5,
                     lines: temperature ? [.init(values: \.temperatureLine, color: Palette.warm)] : [],
                     big: big, low: low, axis: !low && big || !lower && !co2)
            }
            if lower {
                Plot(model: model, title: "Humidity", symbol: "humidity.fill", color: Palette.cool, unit: "%",
                     value: \.humidity, scale: model.extent(\.humidity, \.water, \.humidityLine, \.waterLine), pad: 2,
                     lines: (water ? [.init(values: \.waterLine, color: Palette.water, dashed: true)] : [])
                         + (humidity ? [.init(values: \.humidityLine, color: Palette.cool)] : []),
                     big: big, low: low, axis: !low && big || !co2)
            }
            if co2 {
                Plot(model: model, title: "CO₂", symbol: "carbon.dioxide.cloud.fill", color: Palette.air, unit: " ppm",
                     value: \.ppm, scale: model.extent(\.ppm), pad: 30,
                     lines: [.init(values: \.ppmLine, color: Palette.air)],
                     big: big, low: low, axis: true)
            }
        }
        .overlay {
            if let message {
                Text(message).font(.callout).foregroundStyle(.secondary)
                    .padding(.horizontal, 8).padding(.vertical, 4)
                    .background(.regularMaterial, in: Capsule())
            }
        }
        .overlay {
            GeometryReader { g in
                if mouse {
                    #if os(macOS)
                    ChartInput(model: model, onEscape: big ? { store.chartOpen = false } : nil) { pointer = $0 }
                    #else
                    ChartInput(model: model, closes: big) { pointer = $0 }
                    #endif
                }
                if let k = model.hovered, let data = model.data { tip(data, k, in: g.size) }
            }
        }
    }

    private var message: String? {
        guard model.loaded else { return nil }
        guard let data = model.data else { return model.zoomed ? "No readings in this span" : "No data yet" }
        guard let r = data.slots(model.fitted), data.temperature[r].contains(where: { $0 != nil }) else { return "No readings in this span" }
        return nil
    }

    /// The readings of one moment, next to the pointer: on its other side
    /// near the right edge, and always inside the plots.
    private func tip(_ data: HistoryData, _ k: Int, in size: CGSize) -> some View {
        let rows: [(Color, String)] = [
            temperature ? (Palette.warm, data.temperature[k].map { String(format: "%.1f°", $0) } ?? "–") : nil,
            humidity ? (Palette.cool, data.humidity[k].map { "\(Int($0.rounded()))%" } ?? "–") : nil,
            water ? (Palette.water, data.grams[k].map { String(format: "%.1f g/m³", $0) } ?? "–") : nil,
            co2 ? (Palette.air, data.ppm[k].map { "\(Int($0.rounded())) ppm" } ?? "–") : nil,
        ].compactMap { $0 }
        let long = model.view.length > 2 * 86_400
        let w: CGFloat = long ? 138 : 96, h = CGFloat(rows.count + 1) * 17 + 12
        let x = pointer?.x ?? PlotSides.left + (size.width - PlotSides.left - PlotSides.right) * (model.pointer ?? 0)
        let y = pointer?.y ?? size.height / 2
        let left = x + 14 + w > size.width ? x - 14 - w : x + 14
        let top = min(max(0, y - h / 2), size.height - h)
        return VStack(alignment: .leading, spacing: 3) {
            Text(when(data.time(k), long: long)).foregroundStyle(.secondary)
            ForEach(rows.indices, id: \.self) { i in
                HStack(spacing: 6) {
                    Circle().fill(rows[i].0).frame(width: 7, height: 7)
                    Text(rows[i].1)
                }
            }
        }
        .font(.caption.weight(.semibold))
        .monospacedDigit()
        .lineLimit(1)
        .padding(.horizontal, 9)
        .frame(width: w, height: h, alignment: .leading)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).stroke(.primary.opacity(0.12)))
        .shadow(color: .black.opacity(0.25), radius: 6, y: 3)
        .offset(x: left, y: top)
        .allowsHitTesting(false)
    }

    private func when(_ t: Double, long: Bool) -> String {
        let d = Date(timeIntervalSince1970: t)
        return long ? d.formatted(.dateTime.month(.abbreviated).day().hour().minute()) : d.formatted(date: .omitted, time: .shortened)
    }

    // MARK: The legend

    private var legend: some View {
        HStack(spacing: 12) {
            series(.temperature, "Temperature", Palette.warm)
            series(.humidity, "Humidity", Palette.cool)
            series(.water, waterText, Palette.water)
            if model.data?.co2 != nil { series(.co2, "CO₂", Palette.air) }
            Spacer(minLength: 0)
        }
        .font(.caption)
    }

    private var waterText: String {
        guard let r = model.extent(\.grams) else { return "Water in air" }
        return String(format: big ? "Water in air %.1f–%.1f g/m³" : "Water %.1f–%.1f g/m³", r.lowerBound, r.upperBound)
    }

    private func series(_ s: ChartSeries, _ title: String, _ color: Color) -> some View {
        let off = model.hidden.contains(s)
        return Button {
            if off { model.hidden.remove(s) } else { model.hidden.insert(s) }
        } label: {
            HStack(spacing: 5) {
                Circle().fill(color).frame(width: 7, height: 7)
                Text(title).strikethrough(off).lineLimit(1)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(.secondary)
        .opacity(off ? 0.45 : 1)
        .help(off ? "Show" : "Hide")
        .accessibilityAddTraits(off ? [] : .isSelected)
    }
}

/// The room beside a plot: for the labels on the left, and for half a dot
/// on the right.
enum PlotSides {
    static let left: CGFloat = 40
    static let right: CGFloat = 8
}

/// One plot: its name and reading, the grid, the lines, and the moment
/// under the pointer.
private struct Plot: View {
    struct Line {
        let values: KeyPath<HistoryData, [Double?]>
        let color: Color
        var dashed = false
    }

    /// The same in every plot, so the pointer means the same time in all.
    private static let left = PlotSides.left
    private static let right = PlotSides.right

    let model: ChartModel
    let title: String
    let symbol: String
    let color: Color
    let unit: String
    /// The readings, for the numbers.
    let value: KeyPath<HistoryData, [Double?]>
    let scale: ClosedRange<Double>?
    let pad: Double
    let lines: [Line]
    let big: Bool
    let low: Bool
    let axis: Bool

    private func text(_ v: Double) -> String { unit == "°" ? String(format: "%.1f°", v) : "\(Int(v.rounded()))\(unit)" }

    /// The last reading, or the lowest and the highest of a zoomed span.
    private var reading: String? {
        guard let data = model.data else { return nil }
        if model.zoomed {
            return model.extent(value).map { text($0.lowerBound) == text($0.upperBound) ? text($0.lowerBound) : "\(text($0.lowerBound)) – \(text($0.upperBound))" }
        }
        return data[keyPath: value].last { $0 != nil }.flatMap { $0 }.map(text)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Label(title, systemImage: symbol)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(.primary)
                    .labelStyle(TintedIcon(color: color))
                Spacer()
                if let reading { Text(reading).font(.subheadline.weight(.bold)).monospacedDigit() }
            }
            let view = model.view, data = model.data, hovered = model.hovered, selection = model.selection
            let bounds = scale.map { ($0.lowerBound - pad)...($0.upperBound + pad) }
            Canvas { c, size in
                draw(&c, size, view, data, bounds, hovered, selection)
            }
            .frame(minHeight: height, maxHeight: big ? .infinity : height)
            .accessibilityLabel(title)
            .accessibilityValue(reading ?? "")
        }
    }

    private var height: CGFloat { (low ? 40 : 92) + (axis ? 18 : 0) }

    private func draw(_ c: inout GraphicsContext, _ size: CGSize, _ view: TimeSpan, _ data: HistoryData?,
                      _ bounds: ClosedRange<Double>?, _ hovered: Int?, _ selection: ClosedRange<Double>?) {
        let box = CGRect(x: Self.left, y: 4, width: max(1, size.width - Self.left - Self.right), height: max(1, size.height - 8 - (axis ? 18 : 0)))
        let x = { (t: Double) in box.minX + (t - view.from) / view.length * box.width }
        let grid = GraphicsContext.Shading.color(.primary.opacity(0.09))
        func rule(_ a: CGPoint, _ b: CGPoint) { c.stroke(Path { $0.move(to: a); $0.addLine(to: b) }, with: grid, lineWidth: 1) }

        // Time: the same lines in both plots.
        let times = ChartModel.times(view, count: max(2, Int(box.width / (big ? 90 : 60))))
        for t in times.at {
            let at = x(t)
            rule(CGPoint(x: at, y: box.minY), CGPoint(x: at, y: box.maxY))
            guard axis else { continue }
            let label = c.resolve(Text(Self.label(t, step: times.step)).font(.caption2).foregroundStyle(.secondary))
            let w = label.measure(in: size).width
            if at - w / 2 >= 0, at + w / 2 <= size.width { c.draw(label, at: CGPoint(x: at, y: box.maxY + 12)) }
        }
        guard let bounds, let data else { return }
        let y = { (v: Double) in box.maxY - (v - bounds.lowerBound) / (bounds.upperBound - bounds.lowerBound) * box.height }
        let ticks = ChartModel.ticks(bounds, count: max(2, Int(box.height / 34)))
        let digits = ticks.count > 1 && ticks[1] - ticks[0] < 0.99 ? 1 : 0
        for v in ticks {
            rule(CGPoint(x: box.minX, y: y(v)), CGPoint(x: box.maxX, y: y(v)))
            c.draw(Text(String(format: "%.\(digits)f", v) + (unit.count == 1 ? unit : "")).font(.caption2).foregroundStyle(.secondary),
                   at: CGPoint(x: box.minX - 6, y: y(v)), anchor: .trailing)
        }

        var inner = c
        inner.clip(to: Path(box.insetBy(dx: -1, dy: -3)))
        if let slots = data.slots(view) {
            // Longer silences stay gaps, as on the page; a missed reading
            // or two does not cut the line.
            let hole = max(3 * (data.to - data.from) / Double(max(1, data.n)), 1200)
            for line in lines {
                var runs: [[CGPoint]] = []
                var last = -Double.infinity
                for i in slots {
                    guard let v = data[keyPath: line.values][i] else { continue }
                    let t = data.time(i)
                    if t - last > hole { runs.append([]) }
                    runs[runs.count - 1].append(CGPoint(x: x(t), y: y(v)))
                    last = t
                }
                for run in runs {
                    var path = Path()
                    path.addLines(run)
                    if !line.dashed, let a = run.first, let b = run.last {
                        var area = path
                        area.addLine(to: CGPoint(x: b.x, y: box.maxY))
                        area.addLine(to: CGPoint(x: a.x, y: box.maxY))
                        area.closeSubpath()
                        inner.fill(area, with: .linearGradient(Gradient(colors: [line.color.opacity(0.32), line.color.opacity(0.02)]),
                                                               startPoint: CGPoint(x: 0, y: box.minY), endPoint: CGPoint(x: 0, y: box.maxY)))
                    }
                    if run.count == 1 {
                        inner.fill(Path(ellipseIn: CGRect(x: run[0].x - 1.5, y: run[0].y - 1.5, width: 3, height: 3)), with: .color(line.color))
                    }
                    inner.stroke(path, with: .color(line.color), style: line.dashed
                        ? StrokeStyle(lineWidth: 1.8, lineCap: .round, lineJoin: .round, dash: [4, 4])
                        : StrokeStyle(lineWidth: 2.5, lineCap: .round, lineJoin: .round))
                }
            }
        }

        if let selection {
            let r = CGRect(x: box.minX + selection.lowerBound * box.width, y: box.minY,
                           width: (selection.upperBound - selection.lowerBound) * box.width, height: box.height)
            c.fill(Path(r), with: .color(.accentColor.opacity(0.2)))
            for edge in [r.minX, r.maxX] {
                c.stroke(Path { $0.move(to: CGPoint(x: edge, y: r.minY)); $0.addLine(to: CGPoint(x: edge, y: r.maxY)) },
                         with: .color(.accentColor.opacity(0.7)), lineWidth: 1)
            }
        }
        if let k = hovered {
            let at = x(data.time(k))
            c.stroke(Path { $0.move(to: CGPoint(x: at, y: box.minY)); $0.addLine(to: CGPoint(x: at, y: box.maxY)) },
                     with: .color(.primary.opacity(0.4)), lineWidth: 1)
            for line in lines {
                guard let v = data[keyPath: line.values][k] else { continue }
                let dot = CGRect(x: at - 4, y: y(v) - 4, width: 8, height: 8)
                c.fill(Path(ellipseIn: dot.insetBy(dx: -2, dy: -2)), with: .color(Platform.background))
                c.fill(Path(ellipseIn: dot), with: .color(line.color))
            }
        }
    }

    /// A day where a day starts, else the time.
    private static func label(_ t: Double, step: Double) -> String {
        let d = Date(timeIntervalSince1970: t)
        if step >= 300 * 86_400 { return d.formatted(.dateTime.year().month(.abbreviated)) }
        if step >= 86_400 || Calendar.current.startOfDay(for: d) == d { return d.formatted(.dateTime.month(.abbreviated).day()) }
        return d.formatted(date: .omitted, time: .shortened)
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
