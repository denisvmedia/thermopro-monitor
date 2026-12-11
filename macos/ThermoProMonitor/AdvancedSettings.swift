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
    @State private var resetting = false

    /// The address on screen is the one in use.
    private var inUse: Bool { store.source == .server && url == store.serverURL }

    var body: some View {
        Section {
            DisclosureGroup(isExpanded: $open) {
                Picker("Readings from", selection: $choice) {
                    ForEach(Source.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.radioGroup)
                if choice == .server { server }
                LabeledContent("Start over") {
                    Button("Reset everything…", role: .destructive) { resetting = true }
                }
            } label: {
                // The whole line opens it: the arrow alone is a small target.
                Text("Advanced")
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                    .onTapGesture { withAnimation { open.toggle() } }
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
        .sheet(isPresented: $resetting) { ResetSheet().environment(store) }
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

    private static let guide = URL(string: "https://github.com/denisvmedia/thermopro-monitor#set-up-a-server")!

    @ViewBuilder private var server: some View {
        TextField("Server address", text: $url, prompt: Text("http://climate:8080"))
            .autocorrectionDisabled()
            .disabled(check != nil)
            .onSubmit(connect)
        Link(destination: Self.guide) {
            Label("How to set up a server", systemImage: "arrow.up.forward.square")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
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
                Text("For people who run the free thermopro-monitor server at home, on a Raspberry Pi or another computer that is always on. The history, the plan and the names then come from it.")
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

/// The last question before everything is gone.
struct ResetSheet: View {
    @Environment(Store.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var history = false
    @State private var working = false

    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 64))
                .foregroundStyle(.red)
                .accessibilityHidden(true)
            Text("Reset everything?").font(.largeTitle.weight(.bold))
            Text("This deletes the floor plan, the names of the rooms and thermometers, the server's address and sign-in, and all settings on this Mac. **It cannot be undone.**")
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            Toggle("Also delete the recorded history", isOn: $history)
            Text(history ? "Every temperature and humidity recorded on this Mac will be gone." : "The recorded temperatures and humidity stay.")
                .font(.callout)
                .foregroundStyle(history ? AnyShapeStyle(.red) : AnyShapeStyle(.secondary))
            Text("The app then restarts as if it were new. A server and its data are not touched.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            HStack {
                // Return cancels: the safe answer is the easy one.
                Button("Cancel") { dismiss() }.keyboardShortcut(.defaultAction)
                Spacer()
                Button("Reset and restart", role: .destructive) {
                    working = true
                    store.reset(history: history)
                }
                .foregroundStyle(.red)
            }
            .controlSize(.large)
            .disabled(working)
        }
        .padding(28)
        .frame(width: 440)
        .background(.red.opacity(0.06))
        .onExitCommand { dismiss() }
    }
}
