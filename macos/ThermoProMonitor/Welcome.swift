import SwiftUI

/// The first start: says where the app lives, asks for Bluetooth with the
/// reason next to the button, shows the thermometers as they are heard,
/// and leads to the floor plan. Without it, a menu bar app starts unnoticed.
struct WelcomeWindow: View {
    static let id = "welcome"
    @Environment(Store.self) private var store
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismissWindow) private var dismissWindow

    private var heard: [String] { store.sensors.map(\.title) }

    var body: some View {
        VStack(spacing: 24) {
            VStack(spacing: 8) {
                Image(nsImage: NSApp.applicationIconImage)
                    .resizable()
                    .frame(width: 112, height: 112)
                    .accessibilityHidden(true)
                Text("ThermoPro Monitor").font(.largeTitle.weight(.semibold))
                HStack(spacing: 4) {
                    Text("It lives in the menu bar, at the top of the screen. Look for")
                    Image(systemName: store.menuIcon).accessibilityLabel("a thermometer")
                }
                .foregroundStyle(.secondary)
            }
            VStack(alignment: .leading, spacing: 18) {
                bluetooth
                thermometers
                step("square.split.bottomrightquarter", "Draw your home", "Start from a simple floor plan and change it until it looks like your home. Then put the thermometers where they are.") {}
            }
            HStack {
                Button("Not Now") { finish(drawing: false) }
                Spacer()
                Button("Draw Your Floor Plan") { finish(drawing: true) }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
            }
            .controlSize(.large)
            Text(Legal.short).font(.caption).foregroundStyle(.tertiary)
        }
        .padding(28)
        .frame(width: 520)
        .fixedSize(horizontal: false, vertical: true)
        .onAppear {
            // The app was a menu bar app until now, and macOS may leave its
            // first window behind the others.
            DispatchQueue.main.async {
                NSApp.windows.first { $0.identifier?.rawValue.hasPrefix(Self.id) == true }?.orderFrontRegardless()
            }
        }
    }

    @ViewBuilder private var bluetooth: some View {
        if store.source == .local, store.bluetoothAsk {
            step("antenna.radiowaves.left.and.right", "Allow Bluetooth", "The thermometers send their readings over Bluetooth. macOS asks you to confirm.") {
                Button("Allow…") { store.allowBluetooth() }
            }
        } else if store.source == .local, let problem = store.bluetooth {
            step("exclamationmark.triangle", "Bluetooth", problem) {
                if store.bluetoothDenied { Button("Open System Settings") { BluetoothAccess.openSettings() } }
            }
        } else {
            step("antenna.radiowaves.left.and.right", "Bluetooth is on", "The app only listens. It needs no account and no server.") { done }
        }
    }

    @ViewBuilder private var thermometers: some View {
        if !heard.isEmpty {
            step("thermometer.medium", heard.count == 1 ? "Found 1 thermometer" : "Found \(heard.count) thermometers",
                 heard.joined(separator: ", ") + ". A new one goes by the four characters on its display. You can name it in the floor plan editor.") { done }
        } else if store.bluetooth == nil {
            step("thermometer.medium", "Listening for thermometers", "Keep them near this Mac. The first readings can take a minute.") {
                ProgressView().controlSize(.small)
            }
        } else {
            step("thermometer.medium", "Find the thermometers", "They appear by themselves, with no pairing.") {}
        }
    }

    private var done: some View {
        Image(systemName: "checkmark.circle.fill").foregroundStyle(Palette.ok).accessibilityLabel("Done")
    }

    private func step(_ symbol: String, _ title: String, _ text: String, @ViewBuilder _ trailing: () -> some View) -> some View {
        HStack(alignment: .top, spacing: 14) {
            Image(systemName: symbol).font(.title2).foregroundStyle(.tint).frame(width: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline)
                Text(text).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 12)
            trailing()
        }
    }

    /// On to the main window, with the floor plan editor over it: closing
    /// the editor leaves the person in the app.
    private func finish(drawing: Bool) {
        store.welcomeDone()
        openWindow(id: MainWindow.id)
        if drawing { openWindow(id: PlanEditorWindow.id) }
        dismissWindow(id: Self.id)
    }
}

/// Opening the app again while it runs, from Finder or Spotlight, shows
/// its window: the menu bar icon alone is easy to miss.
final class AppDelegate: NSObject, NSApplicationDelegate {
    /// Set by the menu bar label, the one view that exists from the start.
    @MainActor static var show: (() -> Void)?

    func applicationShouldHandleReopen(_: NSApplication, hasVisibleWindows: Bool) -> Bool {
        // The menu bar item may count as a visible window, so ask the app's
        // own windows.
        if !AppWindow.anyOpen { Self.show?() }
        NSApp.activate()
        return AppWindow.anyOpen
    }
}

/// Opens the welcome at the first start.
struct WelcomeOpener: ViewModifier {
    let store: Store
    @Environment(\.openWindow) private var openWindow
    @MainActor private static var started = false

    func body(content: Content) -> some View {
        content.task {
            guard !Self.started else { return }
            Self.started = true
            AppDelegate.show = { openWindow(id: store.firstRun ? WelcomeWindow.id : MainWindow.id) }
            if store.firstRun { openWindow(id: WelcomeWindow.id) }
        }
    }
}
