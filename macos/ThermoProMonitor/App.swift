import SwiftUI
import UniformTypeIdentifiers

@main
struct ThermoProMonitorApp: App {
    @State private var store = Store()

    var body: some Scene {
        MenuBarExtra {
            Popover().environment(store)
        } label: {
            // The menu bar shows the inside average, like the first tile.
            Label(store.menuTitle, systemImage: store.menuIcon)
                .labelStyle(.titleAndIcon)
                .modifier(ScreenshotOpener())
        }
        .menuBarExtraStyle(.window)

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
    @Environment(Store.self) private var store
    @State private var url = ""
    @State private var choosing = false
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        @Bindable var store = store
        Form {
            #if !STANDALONE
            Picker("Readings from", selection: $store.source) {
                ForEach(Source.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.radioGroup)
            #endif

            if store.source == .server {
                TextField("Server address", text: $url, prompt: Text("http://climate:8080"))
                    .onSubmit { apply() }
                HStack {
                    Spacer()
                    Button("Connect") { apply() }
                        .keyboardShortcut(.defaultAction)
                }
            } else {
                LabeledContent("Floor plan and names") {
                    VStack(alignment: .trailing) {
                        HStack {
                            Button("Edit Floor Plan…") { openWindow(id: PlanEditorWindow.id) }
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
                Picker("Show", selection: $store.menuSensor) {
                    Text("Inside, average").tag("")
                    ForEach(store.sensors, id: \.id) { Text($0.title).tag($0.id) }
                    if !store.menuSensor.isEmpty, !store.sensors.contains(where: { $0.id == store.menuSensor }) {
                        Text("\(store.menuSensor) (not heard yet)").tag(store.menuSensor)
                    }
                }
                Toggle("Temperature", isOn: $store.menuTemperature)
                Toggle("Humidity", isOn: $store.menuHumidity)
            }

            if let error = store.error {
                Text(error).foregroundStyle(.red).font(.callout)
            }
        }
        .formStyle(.grouped)
        .frame(width: 460)
        .onAppear { url = store.serverURL }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.json]) { result in
            if case .success(let file) = result { store.useConfig(file) }
        }
    }

    private func apply() {
        store.serverURL = url
        store.restart()
    }
}

/// Makes the app a regular one while one of its windows is open: with a
/// Dock icon, in Command-Tab and with its menu, so a window behind another
/// app can be found again. With the last window closed, the app goes back
/// to the menu bar only.
struct AppWindow: ViewModifier {
    @MainActor private static var open = 0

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
