import Charts
import SwiftUI

/// The inside average over the chosen period: a smooth curve through the
/// measured steps, each step a dot in the plan's color for its value.
/// Dragging over the chart or the slider looks back in time; Play runs
/// through the day on the plan.
struct TimelineView: View {
    let timeline: Timeline
    let legend: Legend
    @Binding var idx: Int?
    @Binding var span: String
    @State private var playing: Timer?
    /// The step under the pointer: shown on the chart, without moving the
    /// chosen moment. A click or a drag chooses it.
    @State private var hover: Int?
    @Environment(\.colorScheme) private var scheme

    /// A value's color for the chart. On a light card the plan's light
    /// colors would wash out, so they are drawn deeper there; the plan
    /// itself keeps them.
    private func ink(_ v: Double) -> Color {
        let c = legend.color(v)
        return scheme == .dark ? c : c.deepened()
    }

    private var lower: Double { timeline.bounds?.lowerBound ?? 0 }
    private var upper: Double { timeline.bounds?.upperBound ?? 0 }

    private var position: Int { idx ?? timeline.n - 1 }

    private struct Step: Identifiable {
        let id: Int
        let v: Double
    }

    private var steps: [Step] {
        timeline.series.enumerated().compactMap { i, v in v.map { Step(id: i, v: $0) } }
    }

    /// The curve's colors from bottom to top: the plan's scale over the
    /// values the day had.
    private var gradient: LinearGradient {
        let n = 6
        let colors = (0...n).map { ink(lower + (upper - lower) * Double($0) / Double(n)) }
        return LinearGradient(colors: colors, startPoint: .bottom, endPoint: .top)
    }

    /// The soft fill under the curve: the warmest color of the period at
    /// the top, fading out at the bottom.
    private var fill: LinearGradient {
        LinearGradient(stops: [
            .init(color: ink(upper).opacity(0.45), location: 0),
            .init(color: ink((lower + upper) / 2).opacity(0.22), location: 0.5),
            .init(color: ink(lower).opacity(0.03), location: 1),
        ], startPoint: .top, endPoint: .bottom)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Button {
                    playing == nil ? play() : stop()
                } label: {
                    Image(systemName: playing == nil ? "play.fill" : "pause.fill")
                        .frame(width: 14)
                }
                .buttonStyle(.bordered)
                .clipShape(Circle())
                .help(playing == nil ? "Play the period" : "Pause")
                .keyboardShortcut(.space, modifiers: [])
                Label("Inside average", systemImage: "clock")
                    .font(.headline)
                Picker("Period", selection: $span) {
                    ForEach(periods, id: \.value) { Text($0.label).tag($0.value) }
                }
                .pickerStyle(.menu)
                .labelsHidden()
                .fixedSize()
                .help("The period of the timeline")
                Spacer()
                Text(label)
                    .font(.callout.weight(.semibold))
                    .monospacedDigit()
                    .contentTransition(.numericText())
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(.quaternary.opacity(0.6), in: Capsule())
            }
            Chart {
                ForEach(steps) { st in
                    AreaMark(x: .value("Time", st.id), yStart: .value("Base", lower - pad), yEnd: .value("Value", st.v))
                        .foregroundStyle(fill)
                        .interpolationMethod(.catmullRom)
                    LineMark(x: .value("Time", st.id), y: .value("Value", st.v))
                        .foregroundStyle(gradient)
                        .lineStyle(StrokeStyle(lineWidth: 3, lineCap: .round, lineJoin: .round))
                        .interpolationMethod(.catmullRom)
                }
                ForEach(steps) { st in
                    PointMark(x: .value("Time", st.id), y: .value("Value", st.v))
                        .foregroundStyle(ink(st.v).opacity(st.id <= position ? 1 : 0.35))
                        .symbolSize(st.id == position ? 90 : 14)
                }
                RuleMark(x: .value("Now", position))
                    .foregroundStyle(.secondary)
                    .lineStyle(StrokeStyle(lineWidth: 1, dash: [3, 3]))
                if let h = hover, h != position, h < timeline.series.count, let v = timeline.series[h] {
                    RuleMark(x: .value("Pointer", h))
                        .foregroundStyle(.secondary.opacity(0.45))
                        .lineStyle(StrokeStyle(lineWidth: 1))
                        .annotation(position: .top, spacing: 2, overflowResolution: .init(x: .fit(to: .chart), y: .disabled)) {
                            Text("\(tip(h)) · \(v, format: .number.precision(.fractionLength(1)))\(legend.max.hasSuffix("%") ? "%" : "°")")
                                .font(.caption2.weight(.semibold))
                                .monospacedDigit()
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(.regularMaterial, in: Capsule())
                        }
                    PointMark(x: .value("Pointer", h), y: .value("Value", v))
                        .foregroundStyle(ink(v))
                        .symbolSize(50)
                }
            }
            .chartXScale(domain: -0.5...Double(timeline.n) - 0.5)
            .chartYScale(domain: (lower - pad)...(upper + pad))
            .chartXAxis {
                AxisMarks(values: ticks) { v in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5)).foregroundStyle(.quaternary)
                    AxisValueLabel {
                        if let i = v.as(Int.self) { Text(tick(i)) }
                    }
                }
            }
            .chartYAxis {
                if timeline.bounds != nil {
                    AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { v in
                        AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5)).foregroundStyle(.quaternary)
                        AxisValueLabel {
                            if let d = v.as(Double.self) { Text("\(Int(d.rounded()))\(legend.max.hasSuffix("%") ? "%" : "°")") }
                        }
                    }
                }
            }
            .chartOverlay { proxy in
                GeometryReader { geo in
                    Rectangle().fill(.clear).contentShape(Rectangle())
                        .onContinuousHover { phase in
                            switch phase {
                            case .active(let p): hover = step(at: p, proxy, geo)
                            case .ended: hover = nil
                            }
                        }
                        .gesture(DragGesture(minimumDistance: 0).onChanged { g in
                            if let i = step(at: g.location, proxy, geo) { stop(); select(i) }
                        })
                }
            }
            .frame(height: 96)
            .animation(.snappy, value: position)
            Slider(value: Binding(
                get: { Double(position) },
                set: { stop(); select(Int($0.rounded())) }
            ), in: 0...Double(max(timeline.n - 1, 1)), step: 1) {
                Text("Time")
            } minimumValueLabel: {
                Text(timeline.start(span))
            } maximumValueLabel: {
                Text("Now")
            }
            .controlSize(.small)
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .onDisappear { stop() }
    }

    private var pad: Double { max((upper - lower) * 0.15, 0.2) }

    private func date(_ i: Int) -> Date { timeline.date(i) }
    private var long: Bool { timeline.long }
    private var label: String { timeline.live ? "Now" : timeline.label(position) }

    /// Five evenly spaced steps for the time axis.
    private var ticks: [Int] {
        let n = max(timeline.n - 1, 1)
        return (0...4).map { $0 * n / 4 }
    }

    private func tick(_ i: Int) -> String {
        long ? date(i).formatted(.dateTime.month(.abbreviated).day()) : date(i).formatted(.dateTime.hour().minute())
    }

    /// The step at a point of the chart overlay.
    private func step(at p: CGPoint, _ proxy: ChartProxy, _ geo: GeometryProxy) -> Int? {
        guard let frame = proxy.plotFrame else { return nil }
        let x = p.x - geo[frame].origin.x
        guard let v = proxy.value(atX: x, as: Double.self) else { return nil }
        return min(max(Int(v.rounded()), 0), timeline.n - 1)
    }

    private func tip(_ i: Int) -> String {
        long ? date(i).formatted(.dateTime.month(.abbreviated).day().hour().minute()) : date(i).formatted(.dateTime.hour().minute())
    }

    private func select(_ i: Int) {
        let i = min(max(i, 0), timeline.n - 1)
        idx = i >= timeline.n - 1 ? nil : i
    }

    /// Runs from the start of the period (or from the chosen moment) to
    /// now, in about five seconds.
    private func play() {
        if position >= timeline.n - 1 { idx = 0 }
        playing = Timer.scheduledTimer(withTimeInterval: 5.0 / Double(max(timeline.n, 1)), repeats: true) { _ in
            MainActor.assumeIsolated {
                let next = position + 1
                if next >= timeline.n - 1 {
                    idx = nil
                    stop()
                } else {
                    idx = next
                }
            }
        }
    }

    private func stop() {
        playing?.invalidate()
        playing = nil
    }
}

extension Timeline {
    func date(_ i: Int) -> Date { Date(timeIntervalSince1970: from + Double(i) * step) }

    /// More than two days: dates say more than hours ago.
    var long: Bool { Double(n) * step > 2 * 86_400 }

    /// A step: how long ago in a short period, the date in a long one.
    func label(_ i: Int) -> String {
        if i >= n - 1 { return "Now" }
        if long { return date(i).formatted(.dateTime.month(.abbreviated).day().hour().minute()) }
        let minutes = Int(Double(n - 1 - i) * step / 60)
        return minutes >= 60 ? "\(minutes / 60) h \(minutes % 60) min ago" : "\(minutes) min ago"
    }

    /// The start of the period.
    func start(_ span: String) -> String {
        if span == "all" { return date(0).formatted(date: .abbreviated, time: .omitted) }
        let seconds = Double(n) * step
        return seconds >= 2 * 86_400 ? "\(Int((seconds / 86_400).rounded())) days ago" : "\(Int((seconds / 3600).rounded())) h ago"
    }
}
