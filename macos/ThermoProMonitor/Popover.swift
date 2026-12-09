import SwiftUI

/// The panel under the menu bar icon: the summary. The details are in the
/// window.
struct Popover: View {
    @Environment(Store.self) private var store
    @Environment(\.openSettings) private var openSettings
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            header
            content
            footer
        }
        .padding(14)
        .frame(width: 360)
    }

    @ViewBuilder private var content: some View {
        if let message = store.bluetooth {
            Notice(text: message, button: store.bluetoothDenied ? "Open System Settings" : nil) {
                BluetoothAccess.openSettings()
            }
        } else if let error = store.error, store.live == nil {
            Notice(text: error, button: "Settings…") { openSettings() }
        } else if let scene = store.live {
            TilesView(tiles: scene.top)
            PlanView(scene: scene, width: 332, maxHeight: 280, showSelection: false) { room in
                store.sel = room
                showWindow()
            }
        } else {
            ProgressView(store.source == .local ? "Listening for thermometers…" : "Connecting…")
                .frame(maxWidth: .infinity, minHeight: 160)
        }
    }

    private var header: some View {
        HStack {
            Text(store.live?.title ?? "ThermoPro Monitor").font(.headline)
            Spacer()
            if let status = store.live?.status {
                Text(status).font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    private var footer: some View {
        HStack {
            Button("Open Window") { showWindow() }
                .keyboardShortcut(.defaultAction)
            Spacer()
            Button("Settings…") { openSettings() }
            Button("Quit") { NSApp.terminate(nil) }
        }
        .controlSize(.small)
    }

    private func showWindow() {
        openWindow(id: MainWindow.id)
        NSApp.activate()
    }
}

struct Notice: View {
    let text: String
    let button: String?
    let action: () -> Void

    var body: some View {
        VStack(spacing: 10) {
            Text(text).multilineTextAlignment(.center).foregroundStyle(.secondary)
            if let button {
                Button(button, action: action)
            }
        }
        .frame(maxWidth: .infinity, minHeight: 160)
    }
}

/// The window: the plan with its layers and timeline on the left, the
/// selected room on the right.
struct MainWindow: View {
    static let id = "main"
    @Environment(Store.self) private var store

    var body: some View {
        Group {
            if let scene = store.scene {
                content(scene)
            } else if let message = store.bluetooth ?? store.error {
                Notice(text: message, button: nil) {}
            } else {
                ProgressView()
            }
        }
        .frame(minWidth: 960, minHeight: 640)
        .navigationTitle(store.scene?.title ?? "ThermoPro Monitor")
        .onAppear { store.windowOpen = true }
        .onDisappear { store.windowOpen = false }
    }

    private func content(_ scene: PlanScene) -> some View {
        @Bindable var store = store
        return HStack(alignment: .top, spacing: 20) {
            VStack(alignment: .leading, spacing: 12) {
                TilesView(tiles: scene.top, columns: 4)
                Picker("Layer", selection: $store.layer) {
                    Label("Temperature", systemImage: "thermometer.medium").tag("t")
                    Label("Humidity", systemImage: "drop").tag("h")
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .fixedSize()
                PlanView(scene: scene, width: 560, maxHeight: 560) { room in
                    store.sel = room == store.sel ? nil : room
                }
                LegendView(legend: scene.legend).frame(width: 560)
                if let tl = scene.timeline {
                    TimelineView(timeline: tl, idx: $store.idx).frame(width: 560)
                }
            }
            Divider()
            Group {
                if let panel = scene.panel {
                    PanelView(panel: panel, chart: scene.chart, range: $store.range)
                } else {
                    Text("Click a room on the plan to see its readings and history.")
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .frame(minWidth: 300, maxWidth: .infinity, alignment: .topLeading)
        }
        .padding(20)
    }
}

/// The tiles above the plan (topItems on the page).
struct TilesView: View {
    let tiles: [Tile]
    var columns = 2

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: columns), spacing: 8) {
            ForEach(tiles) { t in
                HStack(spacing: 10) {
                    Image(systemName: symbol(t.icon))
                        .foregroundStyle(Color(css: t.color))
                        .frame(width: 30, height: 30)
                        .background(Color(css: t.background), in: RoundedRectangle(cornerRadius: 9))
                    VStack(alignment: .leading, spacing: 0) {
                        Text(t.value).font(.system(.title3, design: .rounded).weight(.bold)).monospacedDigit()
                        Text(t.label).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .padding(8)
                .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 12))
                .accessibilityElement(children: .combine)
            }
        }
    }
}

struct LegendView: View {
    let legend: Legend

    var body: some View {
        HStack(spacing: 8) {
            Text(legend.min).font(.caption2).foregroundStyle(.secondary)
            LinearGradient(stops: legend.stops.map { .init(color: Color(css: $0.color), location: $0.at / 100) },
                           startPoint: .leading, endPoint: .trailing)
                .frame(height: 6)
                .clipShape(Capsule())
            Text(legend.max).font(.caption2).foregroundStyle(.secondary)
        }
        .accessibilityHidden(true)
    }
}

/// The last 24 hours: the inside average and a slider to look back.
struct TimelineView: View {
    let timeline: Timeline
    @Binding var idx: Int?

    var body: some View {
        VStack(spacing: 2) {
            Canvas { ctx, size in
                let span = max(timeline.hi - timeline.lo, 0.0001)
                var p = Path()
                var started = false
                for (i, v) in timeline.series.enumerated() {
                    guard let v else { started = false; continue }
                    let pt = CGPoint(x: size.width * Double(i) / Double(max(timeline.n - 1, 1)),
                                     y: size.height * (1 - (v - timeline.lo) / span))
                    if started { p.addLine(to: pt) } else { p.move(to: pt); started = true }
                }
                ctx.stroke(p, with: .color(.secondary), lineWidth: 1.5)
            }
            .frame(height: 28)
            Slider(value: Binding(
                get: { Double(idx ?? timeline.n - 1) },
                set: { v in
                    let i = Int(v.rounded())
                    idx = i >= timeline.n - 1 ? nil : i
                }
            ), in: 0...Double(max(timeline.n - 1, 1)), step: 1) {
                Text("Time")
            }
            .labelsHidden()
            HStack {
                Text("24 h ago")
                Spacer()
                Text(timeline.live ? "Now" : "Earlier")
            }
            .font(.caption2)
            .foregroundStyle(.secondary)
        }
    }
}
