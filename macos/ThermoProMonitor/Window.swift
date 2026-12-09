import Charts
import SwiftUI

/// The window: rooms in the sidebar, the plan with the tiles and the last
/// 24 hours in the middle, the selected room in the inspector.
struct MainWindow: View {
    static let id = "main"
    @Environment(Store.self) private var store
    @State private var inspector = true

    var body: some View {
        @Bindable var store = store
        NavigationSplitView {
            RoomList(scene: store.scene, selection: $store.sel)
                .navigationSplitViewColumnWidth(min: 210, ideal: 240, max: 320)
        } detail: {
            detail
        }
        .inspector(isPresented: $inspector) {
            Group {
                if let panel = store.scene?.panel {
                    PanelView(panel: panel, chart: store.scene?.chart, range: $store.range)
                } else {
                    ContentUnavailableView("No room selected", systemImage: "square.dashed",
                                           description: Text("Click a room on the plan or in the sidebar."))
                }
            }
            .inspectorColumnWidth(min: 340, ideal: 360, max: 460)
        }
        .toolbar {
            ToolbarItem(placement: .principal) {
                Picker("Layer", selection: $store.layer) {
                    Label("Temperature", systemImage: "thermometer.medium").tag("t")
                    Label("Humidity", systemImage: "humidity").tag("h")
                }
                .pickerStyle(.segmented)
                .help("What the plan colors")
            }
            ToolbarItem(placement: .primaryAction) {
                Button {
                    inspector.toggle()
                } label: {
                    Label("Room", systemImage: "sidebar.trailing")
                }
                .help(inspector ? "Hide the room" : "Show the room")
            }
        }
        .navigationTitle(store.scene?.title ?? "ThermoPro Monitor")
        .navigationSubtitle(store.scene?.status ?? "")
        .frame(minWidth: 1120, minHeight: 700)
        .onAppear { store.windowOpen = true }
        .onDisappear { store.windowOpen = false }
        .onChange(of: store.sel) { _, sel in if sel != nil { inspector = true } }
    }

    @ViewBuilder private var detail: some View {
        if let scene = store.scene {
            DetailView(scene: scene)
        } else if let message = store.bluetooth ?? store.error {
            Notice(text: message, button: nil) {}
        } else {
            ProgressView()
        }
    }
}

/// The rooms with their readings, as a source list.
struct RoomList: View {
    let scene: PlanScene?
    @Binding var selection: String?

    var body: some View {
        List(selection: $selection) {
            if let scene {
                Section("Rooms") {
                    ForEach(scene.rooms.filter { !$0.outside }) { row($0, scene) }
                }
                let outside = scene.rooms.filter(\.outside)
                if !outside.isEmpty {
                    Section("Outside") {
                        ForEach(outside) { row($0, scene) }
                    }
                }
            }
        }
        .listStyle(.sidebar)
    }

    private func row(_ room: Room, _ scene: PlanScene) -> some View {
        let pin = scene.pins.first { $0.room == room.id }
        return HStack {
            Circle()
                .fill(pin.map { Color(css: $0.dot) } ?? Color.secondary.opacity(0.3))
                .frame(width: 8, height: 8)
            Text(room.name)
                .lineLimit(1)
                .truncationMode(.tail)
                .layoutPriority(1)
            Spacer(minLength: 4)
            if let pin {
                Text(pin.text).monospacedDigit().foregroundStyle(pin.stale ? .secondary : .primary)
                    .fixedSize()
                Text(pin.sub).font(.caption).monospacedDigit().foregroundStyle(.secondary)
                    .fixedSize()
            }
        }
        .tag(room.id)
    }
}

struct DetailView: View {
    @Environment(Store.self) private var store
    let scene: PlanScene

    var body: some View {
        @Bindable var store = store
        GeometryReader { geo in
        let columns = geo.size.width > 760 ? 4 : 2
        // Everything but the plan has a fixed height: the tiles, the legend,
        // the timeline and the spacing. The plan gets the rest, so the
        // column scrolls only when the plan would get smaller than 240 pt.
        let fixed = 330.0 + (columns == 4 ? 60 : 128)
        let planHeight = max(geo.size.height - fixed, 240)
        ScrollView {
            VStack(spacing: 14) {
                TilesView(tiles: scene.top, columns: columns)
                VStack(spacing: 12) {
                        // The plan takes the column's width, up to a size
                        // where its labels are still in proportion.
                        PlanView(scene: scene, width: min(max(geo.size.width - 72, 280), 760, planHeight * scene.viewBox[2] / max(scene.viewBox[3], 1)), maxHeight: planHeight) { room in
                            store.sel = room == store.sel ? nil : room
                        }
                        .frame(maxWidth: .infinity)
                        LegendView(legend: scene.legend)
                }
                .graphite()
                if let tl = scene.timeline {
                    TimelineView(timeline: tl, legend: scene.legend, idx: $store.idx, span: $store.span)
                        .graphite()
                }
            }
            .padding(20)
        }
        }
    }
}

extension View {
    /// A card for the plan and the charts. In the light appearance it is a
    /// white sheet with a hairline border and light grid lines, in the
    /// dark one a slate a little lighter than the window.
    func graphite() -> some View { modifier(Slate()) }
}

struct Slate: ViewModifier {
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        let dark = scheme == .dark
        let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
        content
            .padding(14)
            .background(
                dark
                    ? AnyShapeStyle(LinearGradient(colors: [Color(red: 0.20, green: 0.21, blue: 0.235), Color(red: 0.165, green: 0.175, blue: 0.195)], startPoint: .top, endPoint: .bottom))
                    : AnyShapeStyle(Color.white),
                in: shape
            )
            .overlay(shape.stroke(dark ? .white.opacity(0.1) : .black.opacity(0.08), lineWidth: 1))
            .shadow(color: .black.opacity(dark ? 0 : 0.05), radius: 6, y: 2)
    }
}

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
        let colors = (0...n).map { legend.color(timeline.lo + (timeline.hi - timeline.lo) * Double($0) / Double(n)) }
        return LinearGradient(colors: colors, startPoint: .bottom, endPoint: .top)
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
                    AreaMark(x: .value("Time", st.id), yStart: .value("Base", timeline.lo - pad), yEnd: .value("Value", st.v))
                        .foregroundStyle(gradient.opacity(0.25))
                        .interpolationMethod(.catmullRom)
                    LineMark(x: .value("Time", st.id), y: .value("Value", st.v))
                        .foregroundStyle(gradient)
                        .lineStyle(StrokeStyle(lineWidth: 2.5, lineCap: .round))
                        .interpolationMethod(.catmullRom)
                }
                ForEach(steps) { st in
                    PointMark(x: .value("Time", st.id), y: .value("Value", st.v))
                        .foregroundStyle(legend.color(st.v).opacity(st.id <= position ? 1 : 0.35))
                        .symbolSize(st.id == position ? 90 : 14)
                }
                RuleMark(x: .value("Now", position))
                    .foregroundStyle(.secondary)
                    .lineStyle(StrokeStyle(lineWidth: 1, dash: [3, 3]))
            }
            .chartXScale(domain: -0.5...Double(timeline.n) - 0.5)
            .chartYScale(domain: (timeline.lo - pad)...(timeline.hi + pad))
            .chartXAxis {
                AxisMarks(values: ticks) { v in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5)).foregroundStyle(.quaternary)
                    AxisValueLabel {
                        if let i = v.as(Int.self) { Text(tick(i)) }
                    }
                }
            }
            .chartYAxis {
                AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { v in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5)).foregroundStyle(.quaternary)
                    AxisValueLabel {
                        if let d = v.as(Double.self) { Text("\(Int(d.rounded()))\(legend.max.hasSuffix("%") ? "%" : "°")") }
                    }
                }
            }
            .chartXSelection(value: Binding(
                get: { nil as Int? },
                set: { v in if let v { stop(); select(v) } }
            ))
            .frame(height: 96)
            .animation(.snappy, value: position)
            Slider(value: Binding(
                get: { Double(position) },
                set: { stop(); select(Int($0.rounded())) }
            ), in: 0...Double(max(timeline.n - 1, 1)), step: 1) {
                Text("Time")
            } minimumValueLabel: {
                Text(start)
            } maximumValueLabel: {
                Text("Now")
            }
            .controlSize(.small)
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .onDisappear { stop() }
    }

    private var pad: Double { max((timeline.hi - timeline.lo) * 0.15, 0.2) }

    private func date(_ i: Int) -> Date { Date(timeIntervalSince1970: timeline.from + Double(i) * timeline.step) }
    private var long: Bool { Double(timeline.n) * timeline.step > 2 * 86_400 }

    /// The chosen moment: how long ago in a short period, the date in a
    /// long one.
    private var label: String {
        if timeline.live || position >= timeline.n - 1 { return "Now" }
        if long { return date(position).formatted(.dateTime.month(.abbreviated).day().hour().minute()) }
        let minutes = Int(Double(timeline.n - 1 - position) * timeline.step / 60)
        return minutes >= 60 ? "\(minutes / 60) h \(minutes % 60) min ago" : "\(minutes) min ago"
    }

    /// Five evenly spaced steps for the time axis.
    private var ticks: [Int] {
        let n = max(timeline.n - 1, 1)
        return (0...4).map { $0 * n / 4 }
    }

    private func tick(_ i: Int) -> String {
        long ? date(i).formatted(.dateTime.month(.abbreviated).day()) : date(i).formatted(.dateTime.hour().minute())
    }

    /// The start of the period, under the slider.
    private var start: String {
        if span == "all" { return date(0).formatted(date: .abbreviated, time: .omitted) }
        let seconds = Double(timeline.n) * timeline.step
        return seconds >= 2 * 86_400 ? "\(Int((seconds / 86_400).rounded())) days ago" : "\(Int((seconds / 3600).rounded())) h ago"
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
