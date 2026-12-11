import ServiceManagement
import SwiftUI

/// The switch that starts the app with the Mac. Off until the person turns
/// it on. macOS keeps the answer, and it can also be changed in System
/// Settings, so it is read again whenever the app comes to the front.
struct OpenAtLogin: View {
    @State private var on = false
    @State private var problem: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Toggle("Open at login", isOn: Binding(get: { on }, set: { change($0) }))
            if let problem {
                Text(problem).font(.caption).foregroundStyle(.red)
                Button("Open Login Items settings…") { SMAppService.openSystemSettingsLoginItems() }.controlSize(.small)
            }
        }
        .onAppear(perform: read)
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in read() }
    }

    private func read() {
        let status = SMAppService.mainApp.status
        on = status == .enabled || status == .requiresApproval
        problem = status == .requiresApproval ? "macOS waits for you to allow it in System Settings." : nil
    }

    private func change(_ wanted: Bool) {
        do {
            if wanted { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            read()
        } catch {
            read()
            problem = "macOS did not accept it: \(error.localizedDescription)"
        }
    }
}
