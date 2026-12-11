import Charts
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
                PanelView(panel: panel, chart: store.chart, range: $store.range)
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

/// An air conditioner: where it is, what it does now, and its controls,
/// as on the page. The controls work when the server lets anyone change
/// the units (`--control open`); with sign-in they are shown read-only.
struct AcPanel: View {
    @Environment(Store.self) private var store
    let ac: AirConditioner
    let scene: PlanScene
    /// False for a snapshot: ImageRenderer draws no scroll views.
    var scrolls = true

    private static let modes: [(String, String, String)] = [
        ("AUTO", "Auto", "a.circle"), ("COOL", "Cool", "snowflake"), ("HEAT", "Heat", "sun.max"),
        ("DRY", "Dry", "drop"), ("FAN", "Fan", "fan"),
    ]
    private static let fans = ["QUIET", "LOW", "MEDIUM_LOW", "MEDIUM", "MEDIUM_HIGH", "HIGH"]

    var body: some View {
        if scrolls { ScrollView { content } } else { content }
    }

    private var content: some View {
        let room = scene.rooms.first { $0.id == ac.room }?.name
        return VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(ac.name).font(.title2.weight(.semibold))
                    Text(room.map { "Air conditioner in \($0)" } ?? "Air conditioner").foregroundStyle(.secondary)
                }
                if let unit = store.ac(ac.name) {
                    controls(unit, locked: !(store.acs?.canChange ?? false))
                } else {
                    summary
                }
                if ac.past {
                    Label("The plan shows an earlier moment. The controls are for now.", systemImage: "clock.arrow.circlepath")
                        .font(.callout).foregroundStyle(.secondary)
                }
            }
            .padding(20)
    }

    /// Before the core has answered, or when it lost the service: what the
    /// scene knows.
    private var summary: some View {
        HStack(spacing: 12) {
            Image(systemName: "air.conditioner.horizontal")
                .font(.system(size: 30))
                .foregroundStyle(ac.on ? (ac.cool ? Palette.cool : Palette.warm) : .secondary)
            VStack(alignment: .leading, spacing: 2) {
                Text(ac.on ? (ac.cool ? "Cooling" : "On") : "Off").font(.title3.weight(.semibold))
                Text(ac.title).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    @ViewBuilder private func controls(_ u: AcUnit, locked: Bool) -> some View {
        let tint = u.mode == "COOL" ? Palette.cool : Palette.warm
        let set = u.temperature ?? 22
        // The power and the target.
        VStack(spacing: 12) {
            HStack {
                Label(u.on ? "On" : "Off", systemImage: "power")
                    .font(.headline)
                    .foregroundStyle(u.on ? tint : .secondary)
                Spacer()
                Toggle("Power", isOn: Binding(get: { u.on }, set: { store.changeAc(u.name, AcCommand(status: $0 ? "ON" : "OFF")) }))
                    .toggleStyle(.switch).labelsHidden()
            }
            HStack(spacing: 18) {
                stepButton("minus", "Lower the target") { store.changeAc(u.name, AcCommand(temperature: max(5, set - 1))) }
                VStack(spacing: 0) {
                    Text("\(Int(set))°")
                        .font(.system(size: 46, weight: .semibold, design: .rounded))
                        .monospacedDigit()
                        .foregroundStyle(u.on ? .primary : .secondary)
                        .contentTransition(.numericText(value: set))
                    Text(u.on ? "target" : "off").font(.caption).foregroundStyle(.secondary)
                }
                .frame(minWidth: 100)
                stepButton("plus", "Raise the target") { store.changeAc(u.name, AcCommand(temperature: min(30, set + 1))) }
            }
            .frame(maxWidth: .infinity)
            Gauge(value: min(max(set, 17), 30), in: 17...30) {}
                .gaugeStyle(.accessoryLinear)
                .tint(u.on ? tint : .gray)
        }
        .padding(14)
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .disabled(locked)

        // The mode.
        let modes = Self.modes.filter { m in u.supported?.mode.map { $0.contains(m.0) } ?? true }
        VStack(alignment: .leading, spacing: 6) {
            Text("Mode").font(.subheadline).foregroundStyle(.secondary)
            Picker("Mode", selection: Binding(get: { u.mode ?? "" }, set: { store.changeAc(u.name, AcCommand(mode: $0)) })) {
                ForEach(modes, id: \.0) { m in Label(m.1, systemImage: m.2).tag(m.0) }
            }
            .pickerStyle(.segmented).labelsHidden()
        }
        .disabled(locked)

        // The fan: a level, or automatic.
        let levels = Self.fans.filter { u.supported?.fanMode?.contains($0) ?? false }
        if !levels.isEmpty {
            let auto = u.supported?.fanMode?.contains("AUTO") ?? false
            let isAuto = u.fanMode == "AUTO"
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("Fan").font(.subheadline).foregroundStyle(.secondary)
                    Spacer()
                    Text(isAuto ? "Automatic" : (u.fanMode ?? "").replacingOccurrences(of: "_", with: " ").capitalized)
                        .font(.subheadline).foregroundStyle(.secondary)
                }
                HStack(spacing: 10) {
                    Image(systemName: "fan").foregroundStyle(.secondary)
                    Slider(value: Binding(get: { Double(levels.firstIndex(of: u.fanMode ?? "") ?? 0) },
                                          set: { store.changeAc(u.name, AcCommand(fanMode: levels[Int($0.rounded())])) }),
                           in: 0...Double(max(levels.count - 1, 1)), step: 1)
                        .opacity(isAuto ? 0.45 : 1)
                    if auto {
                        Toggle("Auto", isOn: Binding(get: { isAuto }, set: {
                            store.changeAc(u.name, AcCommand(fanMode: $0 ? "AUTO" : levels[levels.count / 2]))
                        }))
                        .toggleStyle(.button)
                    }
                }
            }
            .disabled(locked)
        }

        // What the unit reports.
        Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 6) {
            if let t = u.indoorTemperature { fact("Room, at the unit", "\(fmt(t))°", "house") }
            if let t = u.outdoorTemperature { fact("Outside, at the unit", "\(fmt(t))°", "cloud") }
            if let e = u.energyWh { fact("Energy this year", "\(fmt(e / 1000)) kWh", "bolt") }
        }
        .font(.callout)

        if store.acSending(u.name) {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("Sending to the unit, it confirms in a few seconds").font(.callout).foregroundStyle(.secondary)
            }
        }
        if let e = store.acError {
            Label(e, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.red)
        }
        if store.acs?.connected == false {
            Label("The air conditioner service does not answer. The values may be old.", systemImage: "wifi.exclamationmark")
                .font(.callout).foregroundStyle(.secondary)
        }
        if store.acs?.control == "sign-in" {
            if store.acs?.signedIn == true {
                HStack {
                    Label("Signed in", systemImage: "person.crop.circle.badge.checkmark")
                        .font(.callout).foregroundStyle(.secondary)
                    Spacer()
                    Button("Sign out") { store.signOut() }.controlSize(.small)
                }
            } else {
                HStack {
                    Label("View only until you sign in.", systemImage: "lock")
                        .font(.callout).foregroundStyle(.secondary)
                    Spacer()
                    Button("Sign in…") { store.signingIn = true }
                        .disabled(store.acs?.signIn == nil)
                }
            }
        } else if locked {
            Label("View only. Changes are turned off on this server.", systemImage: "lock")
                .font(.callout).foregroundStyle(.secondary)
        }
    }

    private func stepButton(_ symbol: String, _ help: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.title3.weight(.semibold)).frame(width: 34, height: 34)
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.circle)
        .help(help)
    }

    @ViewBuilder private func fact(_ label: String, _ value: String, _ symbol: String) -> some View {
        GridRow {
            Label(label, systemImage: symbol).foregroundStyle(.secondary)
            Text(value).monospacedDigit()
        }
    }

    private func fmt(_ v: Double) -> String {
        v == v.rounded() ? String(Int(v)) : String(format: "%.1f", v)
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
                        PlanView(scene: scene, width: min(max(geo.size.width - 72, 280), 760, planHeight * scene.viewBox[2] / max(scene.viewBox[3], 1)), maxHeight: planHeight, device: store.device) { d in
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
            // A frosted sheet, as on the system's own panels: the material
            // lets a little of what is behind show through, and a tint
            // keeps the plan and the charts on a calm, even ground.
            .background(
                dark
                    ? AnyShapeStyle(LinearGradient(colors: [Color(red: 0.20, green: 0.21, blue: 0.235).opacity(0.55), Color(red: 0.165, green: 0.175, blue: 0.195).opacity(0.55)], startPoint: .top, endPoint: .bottom))
                    : AnyShapeStyle(Color.white.opacity(0.55)),
                in: shape
            )
            .background(.regularMaterial, in: shape)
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
        let colors = (0...n).map { ink(timeline.lo + (timeline.hi - timeline.lo) * Double($0) / Double(n)) }
        return LinearGradient(colors: colors, startPoint: .bottom, endPoint: .top)
    }

    /// The soft fill under the curve: the warmest color of the period at
    /// the top, fading out at the bottom.
    private var fill: LinearGradient {
        LinearGradient(stops: [
            .init(color: ink(timeline.hi).opacity(0.45), location: 0),
            .init(color: ink((timeline.lo + timeline.hi) / 2).opacity(0.22), location: 0.5),
            .init(color: ink(timeline.lo).opacity(0.03), location: 1),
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
                    AreaMark(x: .value("Time", st.id), yStart: .value("Base", timeline.lo - pad), yEnd: .value("Value", st.v))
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
