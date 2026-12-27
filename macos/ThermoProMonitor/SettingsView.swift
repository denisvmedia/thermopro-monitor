import SwiftUI

/// The settings, one tab per subject. The window is as tall as the open tab
/// needs, and the last tab opens again.
struct SettingsView: View {
    @Environment(Store.self) private var store
    @AppStorage("settingsTab") private var tab = Part.general

    enum Part: String { case general, thermometers, weather, menuBar, advanced }

    /// Without the tabs that have nothing to set now: a server has its own
    /// thermometers and plan, and the example home has no weather.
    private var shown: Part {
        switch tab {
        case .thermometers where store.source == .server: .general
        case .weather where store.demo: .general
        default: tab
        }
    }

    var body: some View {
        TabView(selection: Binding(get: { shown }, set: { tab = $0 })) {
            SettingsTab { GeneralSettings() }
                .tabItem { Label("General", systemImage: "gearshape") }.tag(Part.general)
            if store.source == .local {
                SettingsTab { ThermometerSettings() }
                    .tabItem { Label("Thermometers", systemImage: "thermometer.medium") }.tag(Part.thermometers)
            }
            if !store.demo {
                SettingsTab { WeatherSettings(store: store) }
                    .tabItem { Label("Weather", systemImage: "cloud.sun") }.tag(Part.weather)
            }
            SettingsTab { MenuBarSettings() }
                .tabItem { Label("Menu Bar", systemImage: "menubar.rectangle") }.tag(Part.menuBar)
            SettingsTab { AdvancedSettings() }
                .tabItem { Label("Advanced", systemImage: "gearshape.2") }.tag(Part.advanced)
        }
    }
}

/// The form of one tab. What went wrong is on each of them: the button of
/// the menu bar panel opens the settings because of it.
private struct SettingsTab<Content: View>: View {
    @Environment(Store.self) private var store
    @ViewBuilder let content: Content

    var body: some View {
        Form {
            content
            if let error = store.error {
                Text(error).foregroundStyle(.red).font(.callout)
            }
        }
        .formStyle(.grouped)
        .frame(width: 480)
        .modifier(AsTallAsNeeded())
    }
}

private struct GeneralSettings: View {
    @Environment(Store.self) private var store

    var body: some View {
        @Bindable var store = store
        Section { OpenAtLogin() }
        Section {
            Picker("Temperature", selection: $store.degrees) {
                ForEach(Degrees.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)
            Picker("Appearance", selection: $store.appearance) {
                ForEach(Appearance.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)
        }
        FullVersionSettings()
        Section {
            // The app's own menu shows only while a window is open.
            AboutButton()
        }
    }
}

/// The plan, the history and the air monitors of this Mac.
private struct ThermometerSettings: View {
    @Environment(Store.self) private var store
    @Environment(\.openWindow) private var openWindow
    @State private var choosing = false

    var body: some View {
        @Bindable var store = store
        Section {
            LabeledContent("Floor plan and names") {
                VStack(alignment: .trailing) {
                    HStack {
                        Button("Edit floor plan…") { openWindow(id: PlanEditorWindow.id) }
                        Button("Choose config file…") { choosing = true }
                    }
                    Text("Draw the rooms and place the thermometers, or use a config.json. Without a plan, every thermometer gets a square of its own.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.trailing)
                }
            }
        }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.json]) { result in
            if case .success(let file) = result { store.useConfig(file) }
        }
        Section("History") {
            Toggle("Set thermometer clocks", isOn: $store.syncThermometerClocks)
            Text("HeatPlan can recover missed readings from supported thermometers when they’re back in range. Some models need a clock update to share stored readings. Turn this on to set their clocks to the Mac’s local time before each history read.")
                .font(.caption).foregroundStyle(.secondary)
            ExportHistory()
        }
        if !store.demo {
            Section("Air monitors") { AirMonitors(store: store) }
        }
    }
}

private struct MenuBarSettings: View {
    @Environment(Store.self) private var store
    @AppStorage("panelStart") private var start = PanelStart.plan

    var body: some View {
        @Bindable var store = store
        Section {
            Toggle("Temperature", isOn: $store.menuTemperature)
            Toggle("Humidity", isOn: $store.menuHumidity)
            if store.hasCO2 || store.menuCO2 { Toggle("CO₂", isOn: $store.menuCO2) }
            Picker("Readings of", selection: $store.menuSensor) {
                Text("Inside, average").tag("")
                ForEach(store.sensors, id: \.id) { Text($0.title).tag($0.id) }
                if !store.menuSensor.isEmpty, !store.sensors.contains(where: { $0.id == store.menuSensor }) {
                    let hidden = store.thermometers.contains { $0.id == store.menuSensor }
                    Text("\(store.menuSensor) (\(hidden ? "not shown" : "not heard yet"))").tag(store.menuSensor)
                }
            }
            .disabled(store.menuIconOnly)
            if store.menuIconOnly {
                Text("Only the icon is in the menu bar.").font(.caption).foregroundStyle(.secondary)
            } else if store.menuCO2, store.live != nil, store.menuSensorCO2 == nil {
                Text("No air monitor measures CO₂ here.").font(.caption).foregroundStyle(.secondary)
            }
        }
        Section("Panel") {
            Picker("Opens with", selection: $start) {
                ForEach(PanelStart.allCases) { Text($0.title).tag($0) }
            }
            if store.live != nil, store.advice?.outdoor == nil {
                Text("What to wear needs a weather service. Without one the panel shows the floor plan.").font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}
