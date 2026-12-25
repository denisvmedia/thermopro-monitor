import SwiftUI

/// The averages on one line, then every thermometer and air conditioner.
struct RoomList: View {
    @Environment(Store.self) private var store

    var body: some View {
        @Bindable var store = store
        if let scene = store.scene {
            VStack(alignment: .leading, spacing: 0) {
                // Five, with an air monitor, do not fit on one line.
                let columns = scene.top.count > 4 ? 3 : max(scene.top.count, 1)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12, alignment: .top), count: columns), spacing: 8) {
                    ForEach(scene.top) { tile in
                        if tile.icon == "i-cloud", let outdoor = store.advice?.outdoor {
                            Button { store.card = .outdoor } label: { average(tile, wear: outdoor.wear.first) }
                                .buttonStyle(.plain)
                                .hoverEffect(.highlight)
                                .accessibilityHint("Shows how it is outside and what to wear")
                                .popover(isPresented: $store.card.shows(.outdoor)) { ComfortPopover(scene: scene, card: .outdoor) }
                        } else {
                            average(tile)
                        }
                    }
                }
                .padding(.bottom, 10)
                ForEach(scene.pins.sorted { name($0, scene) < name($1, scene) }) { pin in
                    Divider()
                    row(.sensor(pin.sensor)) { thermometer(pin, scene) }
                }
                let hidden = store.thermometers.filter { !$0.shown }.count
                if hidden > 0 {
                    Divider()
                    NavigationSheet(title: "\(hidden) more thermometer\(hidden == 1 ? "" : "s")") { ShownThermometers() }
                }
                ForEach(scene.airConditioners) { ac in
                    Divider()
                    row(.ac(ac.name)) {
                        Image(systemName: "air.conditioner.horizontal")
                            .foregroundStyle(ac.on ? (ac.cool ? Palette.cool : Palette.warm) : .secondary)
                        Text(ac.name)
                        Spacer(minLength: 4)
                        Text(ac.on ? (ac.cool ? "Cooling" : "On") : "Off").foregroundStyle(.secondary)
                    }
                }
            }
        }
    }

    private func average(_ tile: Tile, wear: Tip? = nil) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 5) {
                Text(tile.value).font(.title3.weight(.bold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
                if let wear { Image(systemName: comfortSymbol(wear.icon)).font(.footnote).foregroundStyle(.tint).accessibilityLabel(wear.title) }
            }
            Text(tile.label).font(.caption).foregroundStyle(.secondary).lineLimit(2)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    private func name(_ pin: Pin, _ scene: PlanScene) -> String {
        scene.rooms.first { $0.id == pin.room }?.name ?? pin.sensor
    }

    private func row(_ device: Device, @ViewBuilder _ content: () -> some View) -> some View {
        Button {
            store.device = device == store.device ? nil : device
        } label: {
            HStack(spacing: 10, content: content)
                .frame(minHeight: 50)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .background {
            RoundedRectangle(cornerRadius: 10)
                .fill(store.device == device ? Color.accentColor.opacity(0.12) : .clear)
                .padding(.horizontal, -8)
        }
        .hoverEffect(.highlight)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(store.device == device ? [.isButton, .isSelected] : .isButton)
    }

    @ViewBuilder private func thermometer(_ pin: Pin, _ scene: PlanScene) -> some View {
        Circle().fill(Color(css: pin.dot)).frame(width: 12, height: 12).accessibilityHidden(true)
        VStack(alignment: .leading, spacing: 0) {
            Text(name(pin, scene)).lineLimit(1).minimumScaleFactor(0.75)
            if pin.stale {
                Text("\(pin.sensor), silent\(store.age(pin.sensor).map { ", heard \($0)" } ?? "")").font(.caption).foregroundStyle(.secondary)
            }
        }
        Spacer(minLength: 4)
        if let level = pin.battery.map({ Int($0) }) {
            Image(systemName: Battery.symbol(level)).foregroundStyle(Battery.color(level)).accessibilityLabel("Battery \(Battery.text(level))")
        }
        Text(pin.sub).monospacedDigit().foregroundStyle(.secondary)
        Text(pin.text).fontWeight(.semibold).monospacedDigit().foregroundStyle(pin.stale ? .secondary : .primary)
            .frame(minWidth: 56, alignment: .trailing)
    }
}

/// Everything about the chosen room or air conditioner.
struct DeviceDetails: View {
    /// False where the name already stands above.
    var titled = false
    @Environment(Store.self) private var store

    var body: some View {
        @Bindable var store = store
        if case .ac(let name) = store.device, let scene = store.scene, let ac = scene.airConditioners.first(where: { $0.name == name }) {
            AcPanel(ac: ac, scene: scene, scrolls: false, titled: titled).padding(-20)
        } else if case .sensor(let id) = store.device, let panel = store.scene?.panel, panel.sensor == id {
            VStack(alignment: .leading, spacing: 14) {
                PanelContent(panel: panel, chart: store.chart, range: $store.range, titled: titled, scene: store.advice)
                if panel.silent == true {
                    Text("It may be out of range, or its battery may be empty. Its history stays.").font(.footnote).foregroundStyle(.secondary)
                }
            }
        } else {
            ProgressView().frame(maxWidth: .infinity, minHeight: 160)
        }
    }
}

/// The chosen device beside the plan, with a button back to the list.
struct Chosen: View {
    @Environment(Store.self) private var store

    var body: some View {
        ZStack(alignment: .topTrailing) {
            DeviceDetails(titled: true)
            Button {
                store.device = nil
            } label: {
                Image(systemName: "xmark")
                    .font(.body.weight(.semibold))
                    .frame(width: 44, height: 44)
                    .background(Color(uiColor: .tertiarySystemFill), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Back to the list")
        }
    }
}

/// The history on the whole screen.
struct ChartScreen: View {
    @Environment(Store.self) private var store

    var body: some View {
        @Bindable var store = store
        VStack(spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(store.scene?.panel?.name ?? "History").font(.title2.weight(.semibold))
                Text(store.scene?.panel?.sensor ?? "").foregroundStyle(.secondary)
                Spacer()
                Button("Done") { store.chartOpen = false }.fontWeight(.semibold).frame(minHeight: 44)
            }
            HistoryChart(model: store.chart, range: $store.range, big: true)
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
    }
}
