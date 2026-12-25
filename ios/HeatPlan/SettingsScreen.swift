import SwiftUI

struct SettingsScreen: View {
    @Environment(Store.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var choosing = false
    @State private var incoming: IncomingPlan?
    @State private var problem: String?

    let editPlan: () -> Void

    var body: some View {
        @Bindable var store = store
        NavigationStack {
            Form {
                if store.source == .local {
                    Section {
                        if !store.demo {
                            Button("Edit floor plan", systemImage: "pencil") {
                                editPlan()
                                dismiss()
                            }
                        }
                        Button("Open a plan", systemImage: "folder") { choosing = true }
                        if let file = PlanEditorModel.current().file, FileManager.default.fileExists(atPath: Store.configFile.path) {
                            ShareLink(item: file) { Label("Send your plan", systemImage: "square.and.arrow.up") }
                        }
                        if let problem { Text(problem).font(.footnote).foregroundStyle(.red) }
                    } header: {
                        Text("Floor plan and names")
                    } footer: {
                        Text("The same file works in HeatPlan on a Mac, \(Platform.device == "this iPad" ? "an iPhone" : "an iPad") and on a server.")
                    }
                }
                Section {
                    Picker("Temperature", selection: $store.degrees) {
                        ForEach(Degrees.allCases) { Text($0.title).tag($0) }
                    }
                    Picker("Appearance", selection: $store.appearance) {
                        ForEach(Appearance.allCases) { Text($0.title).tag($0) }
                    }
                    Picker("Timeline period", selection: $store.span) {
                        ForEach(periods, id: \.value) { Text($0.label).tag($0.value) }
                    }
                }
                if store.source == .local, !store.demo {
                    Section("Air monitors") { AirMonitors(store: store) }
                }
                if !store.demo {
                    Section("Weather") { WeatherSettings(store: store) }
                }
                if store.source == .local {
                    Section("History") {
                        if !store.full, !store.demo {
                            NavigationLink { FullVersionScreen() } label: { Label("Export as CSV", systemImage: "lock") }
                        } else if let file = store.historyFile {
                            ShareLink(item: file, preview: SharePreview(HistoryFile.name)) { Label("Export as CSV", systemImage: "tablecells") }
                        }
                        Toggle("Set thermometer clocks", isOn: $store.syncThermometerClocks)
                        Text("HeatPlan hears the thermometers while the app is open. Some models need a clock update to share stored readings. Turn this on to set their clocks to this device’s local time before each history read.")
                            .font(.footnote).foregroundStyle(.secondary)
                    }
                }
                Section {
                    if store.full {
                        LabeledContent("Full version", value: "Purchased")
                    } else {
                        NavigationLink { FullVersionScreen() } label: { Label("Full version", systemImage: "sparkles") }
                        if store.thermometers.count > Store.freeThermometers {
                            NavigationLink { ShownThermometers() } label: { Label("Thermometers shown", systemImage: "thermometer.medium") }
                        }
                    }
                }
                Section {
                    NavigationLink("Advanced") { AdvancedScreen(close: { dismiss() }) }
                    NavigationLink("About HeatPlan") { AboutScreen() }
                }
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.json], onCompletion: opened)
        .confirmPlan($incoming, message: IncomingPlan.replacement) { plan in
            do {
                try plan.use(in: store)
                dismiss()
            } catch {
                problem = Store.text(error)
            }
        }
    }

    private func opened(_ result: Result<URL, Error>) {
        guard case .success(let url) = result else { return }
        do {
            incoming = try IncomingPlan(file: url)
            problem = nil
        } catch {
            problem = "\(url.lastPathComponent) is not a plan: \(Store.text(error))"
        }
    }
}

/// The part of the settings most people never need: a server instead of
/// this device's Bluetooth, the example, and starting over.
private struct AdvancedScreen: View {
    let close: () -> Void
    @Environment(Store.self) private var store
    @State private var choice = Source.local
    @State private var server = ServerChoice()
    @State private var resetting = false
    @State private var history = false

    var body: some View {
        Form {
            Section {
                Picker("Readings from", selection: $choice) {
                    ForEach(Source.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.inline)
                .labelsHidden()
            } header: {
                Text("Readings from")
            } footer: {
                Text("A server is for people who run the free thermopro-monitor at home, on a computer that is always on. The history, the plan and the names then come from it, with no empty time. Nothing else needs it.")
            }
            if choice == .server {
                if store.full {
                    address
                } else {
                    Section {
                        NavigationLink("Full version") { FullVersionScreen() }
                    } footer: {
                        Text("Reading a server is a part of the full version.")
                    }
                }
            }
            Section {
                Button(store.demo ? "Leave the example home" : "Look at an example home") {
                    store.showDemo(!store.demo)
                    close()
                }
            } footer: {
                Text("A made-up flat with four thermometers, to see what the app does.")
            }
            Section {
                Toggle("Also delete the recorded history", isOn: $history)
                Button("Reset everything…", role: .destructive) { resetting = true }
            } header: {
                Text("Start over")
            } footer: {
                Text("Deletes the floor plan, the names, the server's address and sign-in, and all settings on \(Platform.device). A server and its data are not touched.")
            }
        }
        .navigationTitle("Advanced")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            choice = store.source
            server.url = store.serverURL
        }
        .onDisappear { server.stop() }
        .onChange(of: choice) {
            server.stop()
            server.clearProblem()
            if choice == .local { store.useBluetooth() }
        }
        .confirmationDialog("Reset everything?", isPresented: $resetting, titleVisibility: .visible) {
            Button(history ? "Reset and delete the history" : "Reset", role: .destructive) {
                close()
                store.reset(history: history)
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(history ? "Your plan, names, settings and every recorded reading are deleted. It cannot be undone." : "Your plan, names and settings are deleted. The recorded history stays. It cannot be undone.")
        }
    }

    private var address: some View {
        Section {
            TextField("Server address", text: $server.url, prompt: Text("http://climate:8080"))
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.go)
                .disabled(server.checking)
                .onSubmit { server.connect(store) }
            if server.checking {
                HStack {
                    ProgressView()
                    Text("Checking the server…").foregroundStyle(.secondary)
                    Spacer()
                    Button("Cancel") { server.stop() }
                }
            } else {
                Button("Connect") { server.connect(store) }
                    .disabled(server.inUse(store) || server.url.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            Link("How to set up a server", destination: ServerChoice.guide)
        } footer: {
            VStack(alignment: .leading, spacing: 4) {
                if let problem = server.problem {
                    Label(problem, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.red)
                    if problem.hasPrefix("Could not connect") {
                        Text("If this is a local server, allow HeatPlan to use your local network in Settings, then try again.")
                        Button("Open Settings") { BluetoothAccess.openSettings() }
                    }
                    Text(store.source == .server ? "The app still reads \(store.serverURL)." : "The app still uses Bluetooth.")
                } else if server.inUse(store) {
                    Label(server.summary ?? "This server is in use.", systemImage: "checkmark.circle.fill").foregroundStyle(Palette.ok)
                }
            }
        }
    }
}

struct AboutScreen: View {
    private static let source = URL(string: "https://github.com/denisvmedia/thermopro-monitor")!
    private static let privacy = URL(string: "https://github.com/denisvmedia/thermopro-monitor/blob/main/docs/privacy.md")!
    private let licenses = Licenses.load()

    private var version: String {
        let info = Bundle.main.infoDictionary ?? [:]
        return "\(info["CFBundleShortVersionString"] as? String ?? "") (\(info["CFBundleVersion"] as? String ?? ""))"
    }

    var body: some View {
        List {
            Section {
                LabeledContent("Version", value: version)
                Link("Source code", destination: Self.source)
                Link("Privacy", destination: Self.privacy)
            } footer: {
                Text(Legal.notice)
            }
            if let licenses {
                Section("Open source components") {
                    NavigationLink("HeatPlan core") { LicenseText(name: "HeatPlan core", url: Self.source, text: licenses.app) }
                    ForEach(licenses.components) { c in
                        NavigationLink {
                            LicenseText(name: c.name, url: URL(string: c.url), text: licenses.texts[c.text])
                        } label: {
                            VStack(alignment: .leading, spacing: 1) {
                                Text(c.version.isEmpty ? c.name : "\(c.name) \(c.version)")
                                Text(c.license).font(.caption).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("About HeatPlan")
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct LicenseText: View {
    let name: String
    let url: URL?
    let text: String

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                if let url { Link(url.absoluteString, destination: url).font(.callout) }
                Text(text).font(.caption.monospaced()).textSelection(.enabled)
            }
            .padding()
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .navigationTitle(name)
        .navigationBarTitleDisplayMode(.inline)
    }
}
