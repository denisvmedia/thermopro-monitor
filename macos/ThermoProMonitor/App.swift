import SwiftUI
import UniformTypeIdentifiers

@main
struct ThermoProMonitorApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var store = Store()

    var body: some Scene {
        MenuBarExtra {
            Popover().environment(store)
        } label: {
            // The menu bar shows the inside average, like the first tile,
            // or only the icon.
            Group {
                if store.menuTitle.isEmpty {
                    Image(systemName: store.menuIcon).accessibilityLabel("ThermoPro Monitor")
                } else {
                    Label(store.menuTitle, systemImage: store.menuIcon).labelStyle(.titleAndIcon)
                }
            }
            .modifier(ScreenshotOpener(store: store))
            .modifier(WelcomeOpener(store: store))
        }
        .menuBarExtraStyle(.window)

        Window("Welcome", id: WelcomeWindow.id) {
            WelcomeWindow().environment(store).modifier(AppWindow())
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentSize)
        .defaultPosition(.center)
        .commandsRemoved()

        Window("ThermoPro Monitor", id: MainWindow.id) {
            MainWindow().environment(store).modifier(AppWindow())
        }
        .defaultSize(width: 1280, height: 820)

        Window("History", id: ChartWindow.id) {
            ChartWindow().environment(store).modifier(AppWindow())
        }
        .defaultSize(width: 1100, height: 720)

        Window("Floor Plan", id: PlanEditorWindow.id) {
            PlanEditorWindow().environment(store).modifier(AppWindow())
        }
        .defaultSize(width: 1440, height: 940)

        Settings {
            SettingsView().environment(store).modifier(AppWindow())
        }
    }
}

struct SettingsView: View {
    /// Closes the sheet that shows the settings at the first start; nil in
    /// the app's own Settings window.
    var done: (() -> Void)?
    @Environment(Store.self) private var store
    @State private var choosing = false
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        @Bindable var store = store
        Form {
            if store.source == .local {
                LabeledContent("Floor plan and names") {
                    VStack(alignment: .trailing) {
                        HStack {
                            Button("Edit Floor Plan…") {
                                done?()
                                openWindow(id: PlanEditorWindow.id)
                            }
                            Button("Choose config file…") { choosing = true }
                        }
                        Text("Draw the rooms and place the thermometers, or use a config.json. Without a plan, every thermometer gets a square of its own.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .multilineTextAlignment(.trailing)
                    }
                }
            }
            Picker("Appearance", selection: $store.appearance) {
                ForEach(Appearance.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)

            Section("Menu bar") {
                Toggle("Temperature", isOn: $store.menuTemperature)
                Toggle("Humidity", isOn: $store.menuHumidity)
                Picker("Readings of", selection: $store.menuSensor) {
                    Text("Inside, average").tag("")
                    ForEach(store.sensors, id: \.id) { Text($0.title).tag($0.id) }
                    if !store.menuSensor.isEmpty, !store.sensors.contains(where: { $0.id == store.menuSensor }) {
                        Text("\(store.menuSensor) (not heard yet)").tag(store.menuSensor)
                    }
                }
                .disabled(store.menuIconOnly)
                if store.menuIconOnly {
                    Text("Only the icon is in the menu bar.").font(.caption).foregroundStyle(.secondary)
                }
            }

            if let error = store.error {
                Text(error).foregroundStyle(.red).font(.callout)
            }

            AdvancedSettings()
        }
        .formStyle(.grouped)
        .frame(width: 460)
        .fixedSize(horizontal: false, vertical: true)
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.json]) { result in
            if case .success(let file) = result { store.useConfig(file) }
        }
    }
}

/// The settings as a step of the first start: over the main window, so
/// closing them leaves the person in the app.
struct SetupSheet: View {
    @Environment(Store.self) private var store

    var body: some View {
        VStack(spacing: 0) {
            Text("Set up ThermoPro Monitor").font(.title2.weight(.semibold)).padding(.top, 20)
            SettingsView(done: close)
            HStack {
                Text("Changes apply at once. Later, find them under Settings (Command-comma).")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                Spacer(minLength: 16)
                Button("Done", action: close)
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
            }
            .controlSize(.large)
            .padding([.horizontal, .bottom], 20)
        }
        .frame(width: 460)
    }

    private func close() { store.settingUp = false }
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
