import SwiftUI

/// An air conditioner: where it is, what it does now, and its controls,
/// as on the page. The controls work when the server lets anyone change
/// the units (`--control open`); with sign-in they are shown read-only.
struct AcPanel: View {
    @Environment(Store.self) private var store
    let ac: AirConditioner
    let scene: PlanScene
    /// False for a snapshot: ImageRenderer draws no scroll views.
    var scrolls = true
    /// False where the name already stands above.
    var titled = true

    private static let modes: [(String, String, String)] = [
        ("AUTO", "Auto", "a.circle"), ("COOL", "Cool", "snowflake"), ("HEAT", "Heat", "sun.max"),
        ("DRY", "Dry", "drop"), ("FAN", "Fan", "fan"),
    ]
    #if os(macOS)
    private static let button: CGFloat = 34
    #else
    private static let button: CGFloat = 44
    #endif
    private static let fans = ["QUIET", "LOW", "MEDIUM_LOW", "MEDIUM", "MEDIUM_HIGH", "HIGH"]

    var body: some View {
        if scrolls { ScrollView { content } } else { content }
    }

    private var content: some View {
        let room = scene.rooms.first { $0.id == ac.room }?.name
        return VStack(alignment: .leading, spacing: 14) {
                if titled {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(ac.name).font(.title2.weight(.semibold))
                        Text(room.map { "Air conditioner in \($0)" } ?? "Air conditioner").foregroundStyle(.secondary)
                    }
                }
                if let unit = store.ac(ac.name) {
                    controls(unit, locked: !store.canChangeAc)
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
                    Text(Degrees.text(set, digits: 0))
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
            if let t = u.indoorTemperature { fact("Room, at the unit", degrees(t), "house") }
            if let t = u.outdoorTemperature { fact("Outside, at the unit", degrees(t), "cloud") }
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
            Image(systemName: symbol).font(.title3.weight(.semibold)).frame(width: Self.button, height: Self.button)
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.circle)
        .accessibilityLabel(help)
        .help(help)
    }

    @ViewBuilder private func fact(_ label: String, _ value: String, _ symbol: String) -> some View {
        GridRow {
            Label(label, systemImage: symbol).foregroundStyle(.secondary)
            Text(value).monospacedDigit()
        }
    }

    private func degrees(_ celsius: Double) -> String { fmt(Degrees.value(celsius)) + "°" }

    private func fmt(_ v: Double) -> String {
        v == v.rounded() ? String(Int(v)) : String(format: "%.1f", v)
    }
}
