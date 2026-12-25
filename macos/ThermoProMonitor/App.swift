import AppKit
import SwiftUI
import UniformTypeIdentifiers

@main
struct ThermoProMonitorApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var store = Store()
    @State private var purchase = Purchase()

    var body: some Scene {
        MenuBarExtra {
            Popover().environment(store)
        } label: {
            // The menu bar shows the inside average, like the first tile,
            // or only the icon.
            Group {
                if store.menuTitle.isEmpty {
                    Image(systemName: store.menuIcon).accessibilityLabel("HeatPlan")
                } else {
                    Label(store.menuTitle, systemImage: store.menuIcon).labelStyle(.titleAndIcon)
                }
            }
            .modifier(ScreenshotOpener(store: store))
            .modifier(WelcomeOpener(store: store))
            .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didWakeNotification)) { _ in
                store.resume()
            }
            // The one view that exists from the start.
            .task { purchase.follow(store) }
        }
        .menuBarExtraStyle(.window)

        Window("Welcome", id: WelcomeWindow.id) {
            WelcomeWindow().environment(store).modifier(AppWindow())
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentSize)
        .defaultPosition(.center)
        .commandsRemoved()

        Window("HeatPlan", id: MainWindow.id) {
            MainWindow().environment(store).environment(purchase).modifier(AppWindow())
        }
        .defaultSize(width: 1280, height: 820)
        .commands {
            CommandGroup(replacing: .appInfo) { AboutButton() }
        }

        Window("About HeatPlan", id: AboutWindow.id) {
            AboutWindow().modifier(AppWindow())
        }
        .defaultSize(width: 580, height: 600)
        .defaultPosition(.center)
        .commandsRemoved()

        Window("Floor plan", id: PlanEditorWindow.id) {
            PlanEditorWindow().environment(store).modifier(AppWindow())
        }
        .defaultSize(width: 1440, height: 940)

        Settings {
            SettingsView().environment(store).environment(purchase).modifier(AppWindow())
        }
    }
}

struct SettingsView: View {
    @Environment(Store.self) private var store
    @State private var choosing = false
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        @Bindable var store = store
        Form {
            Section("Startup") {
                OpenAtLogin()
            }

            if store.source == .local {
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
            Picker("Temperature", selection: $store.degrees) {
                ForEach(Degrees.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)
            Picker("Appearance", selection: $store.appearance) {
                ForEach(Appearance.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)

            Section {
                if store.source == .local {
                    Toggle("Set thermometer clocks", isOn: $store.syncThermometerClocks)
                    Text("HeatPlan can recover missed readings from supported thermometers when they’re back in range. Some models need a clock update to share stored readings. Turn this on to set their clocks to the Mac’s local time before each history read.")
                        .font(.caption).foregroundStyle(.secondary)
                    ExportHistory()
                }
            }

            if store.source == .local, !store.demo {
                Section("Air monitors") { AirMonitors(store: store) }
            }

            if !store.demo {
                Section("Weather") { WeatherSettings(store: store) }
            }

            Section("Menu bar") {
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

            if let error = store.error {
                Text(error).foregroundStyle(.red).font(.callout)
            }

            FullVersionSettings()

            AdvancedSettings()

            Section {
                // The app's own menu shows only while a window is open.
                AboutButton()
            }
        }
        .formStyle(.grouped)
        .frame(width: 460)
        .modifier(AsTallAsNeeded())
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.json]) { result in
            if case .success(let file) = result { store.useConfig(file) }
        }
    }
}

/// Makes the app a regular one while one of its windows is open: with a
/// Dock icon, in Command-Tab and with its menu, so a window behind another
/// app can be found again. With the last window closed, the app goes back
/// to the menu bar only.
struct AppWindow: ViewModifier {
    @MainActor private static var open = 0
    @MainActor static var anyOpen: Bool { open > 0 }

    func body(content: Content) -> some View {
        content
            .background(KeepOnScreen())
            .onAppear {
                Self.open += 1
                NSApp.setActivationPolicy(.regular)
                NSApp.activate()
            }
            .onDisappear {
                Self.open = max(0, Self.open - 1)
                if Self.open == 0 { NSApp.setActivationPolicy(.accessory) }
            }
    }
}

struct AboutButton: View {
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Button("About HeatPlan") { openWindow(id: AboutWindow.id) }
    }
}
