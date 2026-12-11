import SwiftUI

/// The part of Settings most people never need, closed until asked for:
/// reading a thermopro-monitor server instead of this Mac's Bluetooth. An
/// address is kept only after the server has passed a check.
struct AdvancedSettings: View {
    @Environment(Store.self) private var store
    @State private var open = false
    @State private var choice = Source.local
    @State private var url = ""
    @State private var check: Task<Void, Never>?
    @State private var problem: String?
    @State private var found: ServerInfo?

    /// The address on screen is the one in use.
    private var inUse: Bool { store.source == .server && url == store.serverURL }

    var body: some View {
        Section {
            DisclosureGroup("Advanced", isExpanded: $open) {
                Picker("Readings from", selection: $choice) {
                    ForEach(Source.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.radioGroup)
                if choice == .server { server }
            }
        }
        .onAppear {
            choice = store.source
            url = store.serverURL
            // Open when a server is in use, so it is clear where the
            // readings come from.
            open = store.source == .server
            // `-snapshotServer <address>`: types it and presses Connect.
            if Screenshots.kind == "settings", let typed = UserDefaults.standard.string(forKey: "snapshotServer") {
                (open, choice, url) = (true, .server, typed)
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { connect() }
            }
        }
        .onDisappear(perform: stop)
        .onChange(of: choice) {
            stop()
            problem = nil
            if choice == .local { store.useBluetooth() }
        }
        .onChange(of: url) {
            problem = nil
            if !inUse { found = nil }
        }
    }

    @ViewBuilder private var server: some View {
        TextField("Server address", text: $url, prompt: Text("http://climate:8080"))
            .autocorrectionDisabled()
            .disabled(check != nil)
            .onSubmit(connect)
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            status
            Spacer(minLength: 12)
            if check != nil {
                ProgressView().controlSize(.small)
                Button("Cancel", action: stop)
            } else {
                Button("Connect", action: connect)
                    .disabled(inUse || url.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
    }

    private var status: some View {
        VStack(alignment: .leading, spacing: 4) {
            if check != nil {
                Text("Checking the server…").foregroundStyle(.secondary)
            } else if let problem {
                Label(problem, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.red)
                if problem.hasPrefix("Could not connect") {
                    Text("If the server is in your home network, check that the app is allowed under System Settings, Privacy & Security, Local Network.")
                        .foregroundStyle(.secondary)
                }
                Text(store.source == .server ? "The app still reads \(store.serverURL)." : "The app still uses this Mac's Bluetooth.")
                    .foregroundStyle(.secondary)
            } else if inUse {
                Label(found.map(summary) ?? "This server is in use.", systemImage: "checkmark.circle.fill").foregroundStyle(Palette.ok)
            } else {
                Text("A thermopro-monitor that runs elsewhere. The history, the plan and the names then come from it.")
                    .foregroundStyle(.secondary)
            }
        }
        .font(.callout)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func summary(_ s: ServerInfo) -> String {
        func count(_ n: UInt32, _ what: String) -> String { "\(n) \(what)\(n == 1 ? "" : "s")" }
        let parts = [count(s.thermometers, "thermometer"), s.airConditioners.map { count($0, "air conditioner") }].compactMap { $0 }
        return "Connected: \(parts.joined(separator: ", "))."
    }

    private func connect() {
        guard check == nil, !inUse else { return }
        problem = nil
        let typed = url
        check = Task {
            let result: Result<ServerInfo, Error>
            do { result = .success(try await store.useServer(typed)) } catch { result = .failure(error) }
            // Stopped by the person: nothing was kept.
            guard !Task.isCancelled else { return }
            check = nil
            switch result {
            case .success(let info):
                found = info
                url = info.url
            case .failure(let e):
                problem = Store.text(e)
            }
        }
    }

    private func stop() {
        check?.cancel()
        check = nil
    }
}
