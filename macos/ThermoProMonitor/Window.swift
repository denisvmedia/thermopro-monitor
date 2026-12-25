import SwiftUI

/// The window: devices in the sidebar, the plan with the tiles and the
/// timeline in the middle, the chosen device in the inspector.
struct MainWindow: View {
    static let id = "main"
    @Environment(Store.self) private var store
    @State private var inspector = true
    @State private var size = CGSize(width: 1280, height: 820)
    @Environment(\.openWindow) private var openWindow

    /// Within the screen too: macOS makes a sheet no wider than that and
    /// cuts off the rest.
    private var chartSize: CGSize {
        let screen = NSScreen.main?.visibleFrame.size ?? size
        return CGSize(width: max(min(size.width, screen.width) - 60, 800), height: max(min(size.height, screen.height) - 40, 440))
    }

    var body: some View {
        @Bindable var store = store
        NavigationSplitView {
            DeviceList(scene: store.scene, selection: $store.device)
                .safeAreaInset(edge: .bottom, spacing: 0) { editionFooter }
                .navigationSplitViewColumnWidth(min: 210, ideal: 240, max: 320)
        } detail: {
            detail
                .background(Frosted().ignoresSafeArea())
        }
        .inspector(isPresented: $inspector) {
            // The backing is a layer of its own under the panel, so it
            // fills the whole column also under a short panel. A frame that
            // stretched the panel over it made the window lay itself out
            // again on every frame.
            ZStack(alignment: .top) {
                Frosted()
                inspectorPanel
            }
            .inspectorColumnWidth(min: 340, ideal: 360, max: 460)
        }
        .toolbar {
            ToolbarItem(placement: .principal) {
                // Two toggles rather than a segmented picker: a segmented
                // control in a toolbar shows the titles without the symbols.
                ControlGroup {
                    layerToggle("Temperature", "thermometer.medium", "t")
                    layerToggle("Humidity", "humidity", "h")
                }
                .help("What the plan colors")
            }
            ToolbarItem(placement: .primaryAction) {
                if let scene = store.advice, !scene.tips.isEmpty {
                    Button {
                        store.card = .home
                    } label: {
                        Label(scene.tips.tips.isEmpty ? "Tips" : "Tips: \(scene.tips.tips.count)", systemImage: scene.tips.tips.isEmpty ? "lightbulb" : "lightbulb.fill")
                            .labelStyle(.titleAndIcon)
                    }
                    .help("What to do about the climate at home")
                    .popover(isPresented: $store.card.shows(.home)) { ComfortPopover(scene: scene, card: .home) }
                }
            }
            ToolbarItem(placement: .primaryAction) {
                Button {
                    if store.source == .server {
                        store.openServerPage()
                    } else {
                        openWindow(id: PlanEditorWindow.id)
                    }
                } label: {
                    Label("Edit plan", systemImage: "square.split.bottomrightquarter")
                        .labelStyle(.titleAndIcon)
                }
                .help(store.source == .server ? "Edit the floor plan on the server's page" : "Draw the floor plan and place the thermometers")
            }
            ToolbarItem(placement: .primaryAction) {
                Button {
                    inspector.toggle()
                } label: {
                    Label(inspector ? "Hide device" : "Show device", systemImage: "sidebar.trailing")
                        .labelStyle(.titleAndIcon)
                }
                .help(inspector ? "Hide the device" : "Show the device")
            }
        }
        // Not while the chart is open: its sheet keeps the size it opened
        // with, and a larger chart would not fit into it.
        .onGeometryChange(for: CGSize.self) { $0.size } action: { if !store.chartOpen { size = $0 } }
        .sheet(isPresented: $store.chartOpen) {
            ChartSheet().environment(store)
                // Nearly the whole window, as the page's full screen chart.
                .frame(width: chartSize.width, height: chartSize.height)
        }
        .navigationTitle(store.scene?.title ?? "HeatPlan")
        .navigationSubtitle(store.scene?.status ?? "")
        .frame(minWidth: 960, minHeight: 520)
        .onAppear { store.windowOpen = true }
        .onDisappear { store.windowOpen = false }
        .onChange(of: store.device) { _, d in if d != nil { inspector = true } }
        .sheet(isPresented: $store.signingIn) {
            if let page = store.acs?.signIn, let url = URL(string: page) {
                SignInSheet(url: url).environment(store)
            }
        }
    }

    private var editionFooter: some View {
        Group {
            if store.full {
                VStack(alignment: .leading, spacing: 6) {
                    Divider().opacity(0.55)
                    HStack(spacing: 4) {
                        Image(systemName: "checkmark.circle.fill")
                            .symbolRenderingMode(.palette)
                            .foregroundStyle(Color.white, Palette.ok)
                            .font(.system(size: 10))
                            .accessibilityHidden(true)
                        Text("Full version")
                            .font(.system(size: 9))
                            .foregroundStyle(.secondary)
                    }
                }
            } else {
                FullVersionButton("Get full version…")
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
    }

    private func layerToggle(_ title: String, _ symbol: String, _ layer: String) -> some View {
        Toggle(isOn: Binding(get: { store.layer == layer }, set: { if $0 { store.layer = layer } })) {
            Label(title, systemImage: symbol).labelStyle(.titleAndIcon)
        }
        .toggleStyle(.button)
    }

    @ViewBuilder private var inspectorPanel: some View {
        @Bindable var store = store
            if case .ac(let name) = store.device, let scene = store.scene, let ac = scene.airConditioners.first(where: { $0.name == name }) {
                AcPanel(ac: ac, scene: scene)
            } else if case .sensor = store.device, let panel = store.scene?.panel {
                PanelView(panel: panel, chart: store.chart, range: $store.range, scene: store.advice)
            } else {
                ContentUnavailableView("No device selected", systemImage: "sensor",
                                       description: Text(store.hasAirConditioners ? "Click a thermometer or an air conditioner on the plan or in the sidebar." : "Click a thermometer on the plan or in the sidebar."))
                    .frame(maxHeight: .infinity)
            }
    }

    @ViewBuilder private var detail: some View {
        if let scene = store.scene {
            DetailView(scene: scene)
        } else if let message = store.bluetooth {
            BluetoothNotice(text: message)
        } else if let message = store.error {
            Notice(text: message, button: nil) {}
        } else {
            ProgressView()
        }
    }
}

/// The devices: thermometers with their readings and air conditioners
/// with their state, as a source list.
struct DeviceList: View {
    let scene: PlanScene?
    @Binding var selection: Device?

    var body: some View {
        List(selection: $selection) {
            if let scene {
                Section("Thermometers") {
                    ForEach(scene.pins.sorted { place($0.room, scene) < place($1.room, scene) }) { pin in
                        HStack {
                            Circle().fill(Color(css: pin.dot)).frame(width: 8, height: 8)
                            VStack(alignment: .leading, spacing: 0) {
                                Text(place(pin.room, scene)).lineLimit(1).truncationMode(.tail)
                                Text(pin.stale ? "\(pin.sensor), offline" : pin.sensor).font(.caption2).foregroundStyle(.secondary)
                            }
                            .layoutPriority(1)
                            Spacer(minLength: 4)
                            Text(pin.text).monospacedDigit().foregroundStyle(pin.stale ? .secondary : .primary).fixedSize()
                            Text(pin.sub).font(.caption).monospacedDigit().foregroundStyle(.secondary).fixedSize()
                            if let level = pin.battery.map({ Int($0) }) {
                                Image(systemName: Battery.symbol(level))
                                    .font(.caption)
                                    // The selected row is blue: white reads better on it.
                                    .foregroundStyle(selection == .sensor(pin.sensor) ? AnyShapeStyle(.primary) : AnyShapeStyle(Battery.color(level)))
                                    .help("Battery: \(Battery.text(level))")
                                    .accessibilityLabel("Battery \(Battery.text(level))")
                            }
                        }
                        .tag(Device.sensor(pin.sensor))
                    }
                    HiddenThermometers()
                }
                if !scene.airConditioners.isEmpty {
                    Section("Air conditioners") {
                        ForEach(scene.airConditioners) { ac in
                            HStack {
                                Image(systemName: "air.conditioner.horizontal")
                                    .foregroundStyle(ac.on ? (ac.cool ? Palette.cool : Palette.warm) : .secondary)
                                Text(ac.name).lineLimit(1).truncationMode(.tail).layoutPriority(1)
                                Spacer(minLength: 4)
                                Text(ac.on ? (ac.cool ? "Cooling" : "On") : "Off")
                                    .font(.caption).foregroundStyle(.secondary).fixedSize()
                            }
                            .tag(Device.ac(ac.name))
                        }
                    }
                }
            }
        }
        .listStyle(.sidebar)
    }

    private func place(_ room: String?, _ scene: PlanScene) -> String {
        scene.rooms.first { $0.id == room }?.name ?? "Not placed"
    }
}

struct DetailView: View {
    @Environment(Store.self) private var store
    let scene: PlanScene

    var body: some View {
        @Bindable var store = store
        GeometryReader { geo in
        let tiles = TilesView.layout(scene.top.count, width: geo.size.width)
        // Everything but the plan has a fixed height: the tiles, the legend,
        // the timeline and the spacing. The plan gets the rest, so the
        // column scrolls only when the plan would get smaller than 240 pt.
        let fixed = 322.0 + 68 * Double(tiles.rows)
        let planHeight = max(geo.size.height - fixed, 240)
        ScrollView {
            VStack(spacing: 14) {
                TilesView(tiles: scene.top, columns: tiles.columns, outdoor: store.advice?.outdoor) { store.card = .outdoor }
                    .popover(isPresented: $store.card.shows(.outdoor), arrowEdge: .bottom) { ComfortPopover(scene: scene, card: .outdoor) }
                VStack(spacing: 12) {
                        // The plan takes the column's width, up to a size
                        // where its labels are still in proportion.
                        ZoomablePlan(scene: scene, width: min(max(geo.size.width - 72, 280), 760, planHeight * scene.viewBox[2] / max(scene.viewBox[3], 1)), maxHeight: planHeight, device: store.device, card: $store.card, advised: !store.serverOffline) { d in
                            store.device = d == store.device ? nil : d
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

/// The desktop behind the window, blurred, as under the system's own
/// windows and sidebars.
struct Frosted: NSViewRepresentable {
    var material: NSVisualEffectView.Material = .underWindowBackground

    func makeNSView(context: Context) -> NSVisualEffectView {
        let v = NSVisualEffectView()
        v.material = material
        v.blendingMode = .behindWindow
        v.state = .followsWindowActiveState
        return v
    }

    func updateNSView(_ v: NSVisualEffectView, context: Context) {
        v.material = material
    }
}
