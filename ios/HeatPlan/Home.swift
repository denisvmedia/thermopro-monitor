import SwiftUI

/// The floor plan, always on screen, with everything else under it or next
/// to it. The size of the window decides the layout, not the device: an
/// iPad in a narrow split looks like a phone.
struct Home: View {
    @Binding var editing: Bool
    @Environment(Store.self) private var store
    @State private var settings = false
    @State private var editAfterSettings = false
    @State private var buying = Pictures.screen == "buy"
    @State private var zoom = PlanZoom.whole
    @AppStorage("panelSize") private var sheet = SheetSize.half
    /// One line, at the person's text size.
    @ScaledMetric(relativeTo: .title) private var line = 76.0

    private enum Arrangement { case stack, side, desk }

    private static func arrangement(_ size: CGSize) -> Arrangement {
        if size.width > size.height, size.width > 600 { return .side }
        return size.width >= 700 ? .desk : .stack
    }

    var body: some View {
        @Bindable var store = store
        GeometryReader { geo in
            content(geo.size)
        }
        .background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
        .sheet(isPresented: $settings, onDismiss: {
            if editAfterSettings {
                editAfterSettings = false
                editing = true
            }
        }) {
            SettingsScreen { editAfterSettings = true }
        }
        .sheet(isPresented: $buying) {
            NavigationStack {
                FullVersionScreen()
                    .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { buying = false } } }
            }
        }
        .fullScreenCover(isPresented: $editing) { EditorScreen().environment(store) }
        .fullScreenCover(isPresented: $store.chartOpen) { ChartScreen().environment(store) }
        .sheet(isPresented: $store.signingIn) {
            if let page = store.acs?.signIn, let url = URL(string: page) {
                SignInSheet(url: url).environment(store)
            }
        }
        .onChange(of: store.source) {
            // Another source has other thermometers.
            store.device = nil
        }
        .onAppear {
            if Pictures.screen == "settings" { settings = true }
            if Pictures.screen == "editor" { editing = true }
        }
    }

    @ViewBuilder private func content(_ size: CGSize) -> some View {
        switch Self.arrangement(size) {
        case .stack:
            if store.device == nil {
                VStack(spacing: 0) {
                    VStack(spacing: 10) {
                        header(wide: false)
                        notices.padding(.horizontal, 8)
                        LayerPicker()
                        plan(width: size.width - 16, height: size.height * 0.46)
                        timeline.padding(.horizontal, 8)
                    }
                    .padding(.horizontal, 8)
                    .padding(.bottom, 10)
                    Card(below: true) { ScrollView { RoomList().padding(16) } }
                }
            } else {
                let heights: [SheetSize: Double] = [.small: line, .half: size.height * 0.52, .full: size.height]
                ZStack(alignment: .bottom) {
                    VStack(spacing: 10) {
                        header(wide: false)
                        notices.padding(.horizontal, 8)
                        if sheet == .small { LayerPicker() }
                        GeometryReader { geo in
                            plan(width: geo.size.width, height: geo.size.height)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                        }
                        if sheet == .small { timeline.padding(.horizontal, 8) }
                    }
                    .padding(.horizontal, 8)
                    .padding(.bottom, 10)
                    // Under the whole screen's panel the plan keeps its place.
                    .frame(height: size.height - (sheet == .small ? line : size.height * 0.52))
                    .frame(maxHeight: .infinity, alignment: .top)
                    .accessibilityHidden(sheet == .full)
                    DeviceSheet(size: $sheet, heights: heights)
                }
            }
        case .side:
            let panel = min(max(size.width * 0.38, 310), 420)
            let low = size.height < 500
            HStack(spacing: 0) {
                VStack(spacing: low ? 6 : 14) {
                    header(wide: true, low: low)
                    // A low window leaves the height to the plan.
                    if !(low && store.demo) { notices }
                    // Whatever the rest leaves.
                    GeometryReader { geo in
                        plan(width: geo.size.width, height: geo.size.height)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                    timeline
                }
                .padding(.horizontal, 16)
                .padding(.vertical, low ? 4 : 12)
                Card(below: false) { ScrollView { lower.padding(16) } }
                    .frame(width: panel)
                    .ignoresSafeArea(edges: .bottom)
            }
        case .desk:
            VStack(spacing: 14) {
                header(wide: true)
                notices
                plan(width: size.width - 40, height: size.height * 0.52)
                timeline
                HStack(alignment: .top, spacing: 16) {
                    Card(below: false) { ScrollView { RoomList().padding(16) } }
                    if store.device != nil {
                        Card(below: false) { ScrollView { Chosen().padding(16) } }
                    }
                }
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
            .animation(.snappy, value: store.device)
        }
    }

    /// The chosen room over the list, or the list.
    @ViewBuilder private var lower: some View {
        if store.device != nil { Chosen() } else { RoomList() }
    }

    @ViewBuilder private var notices: some View {
        if store.demo {
            Notice(symbol: "sparkles", title: "Example data", text: "None of this is real.") {
                Button("Leave") { store.showDemo(false) }.buttonStyle(.bordered)
            }
        } else if store.scene != nil, let problem = store.bluetooth {
            BluetoothProblem(text: problem)
        } else if store.scene != nil, let error = store.error {
            let text = store.serverLastRead.map {
                "Last updated \($0.formatted(date: .abbreviated, time: .shortened)). \(error)"
            } ?? error
            Notice(symbol: "wifi.exclamationmark", title: "Showing the last readings", text: text) {}
        } else if let away = store.away {
            Notice(symbol: "location.slash", title: "No thermometers near you", text: away) {}
        }
    }

    private func header(wide: Bool, low: Bool = false) -> some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 1) {
                Text(store.scene?.title ?? "HeatPlan").font(.title2.weight(.bold)).lineLimit(1)
                Text(store.summary).font(.subheadline.weight(.medium)).foregroundStyle(store.fresh ? Palette.ok : .secondary).lineLimit(1).minimumScaleFactor(0.7)
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            if low, store.demo {
                Button("Leave") { store.showDemo(false) }
                    .buttonStyle(.bordered)
                    .fixedSize()
                    .accessibilityLabel("Leave the example")
            }
            if wide { LayerPicker().frame(width: low ? 210 : 260) }
            if let scene = store.advice, !scene.tips.isEmpty { tips(scene) }
            if store.source == .local, !store.demo {
                round("pencil", "Edit the floor plan") { editing = true }
            }
            round("gearshape", "Settings") { settings = true }
        }
        .padding(.horizontal, wide ? 0 : 8)
        .padding(.top, 4)
    }

    private func tips(_ scene: PlanScene) -> some View {
        @Bindable var store = store
        let count = scene.tips.tips.count
        return round("lightbulb", count == 0 ? "Tips" : "Tips: \(count)") { store.card = .home }
            .overlay(alignment: .topTrailing) {
                if count > 0 {
                    Text("\(count)")
                        .font(.caption2.weight(.bold)).monospacedDigit()
                        .foregroundStyle(.black)
                        .frame(minWidth: 18, minHeight: 18)
                        .background(Palette.warn, in: Circle())
                        .accessibilityHidden(true)
                }
            }
            .popover(isPresented: $store.card.shows(.home)) { ComfortPopover(scene: scene, card: .home) }
    }

    private func round(_ symbol: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.body.weight(.semibold))
                .frame(width: 44, height: 44)
                .background(Color(uiColor: .secondarySystemGroupedBackground), in: Circle())
        }
        .buttonStyle(.plain)
        .hoverEffect(.highlight)
        .accessibilityLabel(label)
    }

    @ViewBuilder private func plan(width: Double, height: Double) -> some View {
        @Bindable var store = store
        if let scene = store.scene {
            let height = max(height, 60)
            let fit = min(max(width, 60), height * scene.viewBox[2] / max(scene.viewBox[3], 1))
            ZoomablePlan(scene: scene, width: fit, maxHeight: height, device: store.device, zoom: $zoom, card: $store.card, advised: !store.serverOffline) { d in
                store.device = d == store.device ? nil : d
            }
            .frame(maxWidth: .infinity)
            if scene.pins.isEmpty { Nothing() }
        } else if let problem = store.bluetooth {
            BluetoothProblem(text: problem).frame(minHeight: 160)
        } else if let error = store.error {
            Notice(symbol: "exclamationmark.triangle", title: "No readings", text: error) {}.frame(minHeight: 160)
        } else {
            ProgressView().frame(maxWidth: .infinity, minHeight: 200)
        }
    }

    @ViewBuilder private var timeline: some View {
        @Bindable var store = store
        if let scene = store.scene, let tl = scene.timeline {
            TouchTimeline(timeline: tl, legend: scene.legend, idx: $store.idx, span: $store.span)
        }
    }
}

/// What the plan shows, to choose with one tap.
private struct LayerPicker: View {
    @Environment(Store.self) private var store

    var body: some View {
        @Bindable var store = store
        Picker("The plan shows", selection: $store.layer) {
            Text("Temperature").tag("t")
            Text("Humidity").tag("h")
        }
        .pickerStyle(.segmented)
        .controlSize(.large)
        .padding(.horizontal, 8)
    }
}

/// The plan as VoiceOver reads it: its rooms with their readings.
struct PlanForVoiceOver: View {
    let scene: PlanScene
    @Environment(Store.self) private var store

    var body: some View {
        VStack {
            ForEach(scene.pins) { pin in
                Button("\(pin.title): \(pin.text), \(pin.sub)") { store.device = .sensor(pin.sensor) }
            }
            ForEach(scene.rooms) { room in
                if !store.serverOffline, let comfort = room.comfort, comfort.at != nil {
                    Button("\(room.name): \(comfort.title)") { store.card = .room(room.id) }
                }
            }
        }
    }
}

/// No thermometer was ever heard.
private struct Nothing: View {
    @Environment(Store.self) private var store

    var body: some View {
        VStack(spacing: 12) {
            ContentUnavailableView {
                Label("No thermometers yet", systemImage: "thermometer.medium.slash")
            } description: {
                Text(store.source == .local
                    ? "Check the batteries and bring one close to \(Platform.device). It appears here by itself, with no pairing."
                    : "The server has no readings yet.")
            } actions: {
                if store.source == .local {
                    Button("Look at an example home") { store.showDemo(true) }.buttonStyle(.bordered)
                }
            }
        }
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// A sheet of paper under or beside the plan.
struct Card<Content: View>: View {
    /// It reaches the bottom of the screen, so only its top is round.
    let below: Bool
    @ViewBuilder let content: Content

    var body: some View {
        let shape = UnevenRoundedRectangle(topLeadingRadius: 20, bottomLeadingRadius: below ? 0 : 20,
                                           bottomTrailingRadius: below ? 0 : 20, topTrailingRadius: 20, style: .continuous)
        content
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .background {
                shape.fill(Color(uiColor: .secondarySystemGroupedBackground))
                    .shadow(color: .black.opacity(0.08), radius: 8, y: -2)
                    .ignoresSafeArea(edges: below ? .bottom : [])
            }
            .clipShape(shape)
            .ignoresSafeArea(edges: below ? .bottom : [])
    }
}

/// One thing to know, with at most one thing to do about it.
struct Notice<Action: View>: View {
    let symbol: String
    let title: String
    let text: String
    @ViewBuilder let action: Action

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: symbol).font(.title3).foregroundStyle(.tint).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.subheadline.weight(.semibold))
                Text(text).font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 4)
            action
        }
        .padding(12)
        .background(Color(uiColor: .secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .accessibilityElement(children: .contain)
    }
}

struct BluetoothProblem: View {
    let text: String
    @Environment(Store.self) private var store

    var body: some View {
        Notice(symbol: "antenna.radiowaves.left.and.right.slash", title: "Bluetooth", text: text) {
            if store.bluetoothAsk { Button("Allow…") { store.allowBluetooth() }.buttonStyle(.borderedProminent) }
            if store.bluetoothDenied { Button("Settings") { BluetoothAccess.openSettings() }.buttonStyle(.borderedProminent) }
        }
    }
}

extension Store {
    /// Whether any thermometer on the plan is heard now.
    var fresh: Bool { !serverOffline && (scene?.pins.contains { !$0.stale } ?? false) }

    /// The line under the title.
    var summary: String {
        guard let scene else { return loading ? "Starting…" : "" }
        if serverOffline { return "Last readings" }
        let all = scene.pins.count, live = scene.pins.filter { !$0.stale }.count
        if all == 0 { return source == .local ? "Listening" : "No thermometers" }
        if live == all { return "Live, \(all) thermometer\(all == 1 ? "" : "s")" }
        return live == 0 ? "Last readings" : "Live, \(live) of \(all) thermometers"
    }

    /// Nothing was heard since the app is open, and there are readings from
    /// before.
    var away: String? {
        guard source == .local, !demo, bluetooth == nil, let scene, !scene.pins.isEmpty, !fresh, let last = seen.values.max() else { return nil }
        return "The plan shows the last readings, from \(last.formatted(.relative(presentation: .named))). They go on by themselves when you are near."
    }

    /// How long ago a thermometer was last heard, when that is not now.
    func age(_ sensor: String) -> String? {
        guard let at = seen[sensor], Date().timeIntervalSince(at) > 600 else { return nil }
        return at.formatted(.relative(presentation: .named))
    }
}
