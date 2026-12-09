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
                GroupBox {
                    VStack(spacing: 12) {
                        // The plan takes the column's width, up to a size
                        // where its labels are still in proportion.
                        PlanView(scene: scene, width: min(max(geo.size.width - 72, 280), 760, planHeight * scene.viewBox[2] / max(scene.viewBox[3], 1)), maxHeight: planHeight) { room in
                            store.sel = room == store.sel ? nil : room
                        }
                        .frame(maxWidth: .infinity)
                        LegendView(legend: scene.legend)
                    }
                    .padding(8)
                }
                if let tl = scene.timeline {
                    GroupBox {
                        TimelineView(timeline: tl, legend: scene.legend, idx: $store.idx)
                            .padding(8)
                    } label: {
                        Label("Last 24 hours, inside average", systemImage: "clock")
                    }
                }
            }
            .padding(20)
        }
        }
    }
}

/// The last 24 hours: a bar per step, colored by the inside average on the
/// plan's scale. Dragging over the bars or the slider looks back in time.
struct TimelineView: View {
    let timeline: Timeline
    let legend: Legend
    @Binding var idx: Int?

    private var position: Int { idx ?? timeline.n - 1 }

    private struct Bar: Identifiable {
        let id: Int
        let v: Double
    }

    private var bars: [Bar] {
        timeline.series.enumerated().compactMap { i, v in v.map { Bar(id: i, v: $0) } }
    }

    var body: some View {
        VStack(spacing: 6) {
            Chart {
                ForEach(bars) { b in
                    BarMark(x: .value("Time", b.id), y: .value("Value", b.v - timeline.lo + (timeline.hi - timeline.lo) * 0.15))
                        .foregroundStyle(legend.color(b.v).opacity(b.id <= position ? 1 : 0.3))
                        .cornerRadius(2)
                }
                RuleMark(x: .value("Now", position))
                    .foregroundStyle(.primary)
                    .lineStyle(StrokeStyle(lineWidth: 1.5))
                    .annotation(position: .top, alignment: .center, spacing: 2) {
                        Text(label)
                            .font(.caption2.weight(.semibold))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(.regularMaterial, in: Capsule())
                    }
            }
            .chartXScale(domain: -0.5...Double(timeline.n) - 0.5)
            .chartXAxis(.hidden)
            .chartYAxis(.hidden)
            .chartXSelection(value: Binding(
                get: { nil as Int? },
                set: { v in if let v { select(v) } }
            ))
            .frame(height: 64)
            .animation(.snappy, value: position)
            Slider(value: Binding(
                get: { Double(position) },
                set: { select(Int($0.rounded())) }
            ), in: 0...Double(max(timeline.n - 1, 1)), step: 1) {
                Text("Time")
            } minimumValueLabel: {
                Text("24 h ago")
            } maximumValueLabel: {
                Text("Now")
            }
            .controlSize(.small)
            .font(.caption)
            .foregroundStyle(.secondary)
        }
    }

    private var label: String {
        // The timeline covers 24 hours in n steps.
        let minutes = (timeline.n - 1 - position) * 24 * 60 / max(timeline.n - 1, 1)
        if timeline.live || minutes == 0 { return "Now" }
        return minutes >= 60 ? "\(minutes / 60) h \(minutes % 60) min ago" : "\(minutes) min ago"
    }

    private func select(_ i: Int) {
        let i = min(max(i, 0), timeline.n - 1)
        idx = i >= timeline.n - 1 ? nil : i
    }
}
