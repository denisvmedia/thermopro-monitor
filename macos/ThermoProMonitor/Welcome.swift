import SwiftUI

/// The first start: says where the app lives, asks for Bluetooth with the
/// reason next to the button, shows the thermometers as they are heard,
/// and leads to the floor plan. Without it, a menu bar app starts unnoticed.
struct WelcomeWindow: View {
    static let id = "welcome"
    @Environment(Store.self) private var store
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismissWindow) private var dismissWindow

    /// In the order they were heard, so a row keeps its place.
    @State private var heard: [HeardSensor] = []
    @State private var slow = false

    var body: some View {
        ScrollView {
        VStack(spacing: 18) {
            VStack(spacing: 6) {
                Image(nsImage: NSApp.applicationIconImage)
                    .resizable()
                    .frame(width: 84, height: 84)
                    .accessibilityHidden(true)
                Text("HeatPlan").font(.largeTitle.weight(.semibold))
                Text("for ThermoPro thermometers").foregroundStyle(.secondary)
                HStack(spacing: 4) {
                    Text("It lives in the menu bar, at the top of the screen. Look for")
                    Image(systemName: store.menuIcon).accessibilityLabel("a thermometer")
                }
                .foregroundStyle(.secondary)
            }
            VStack(alignment: .leading, spacing: 16) {
                bluetooth
                thermometers
                step("square.split.bottomrightquarter", "Draw your home", "Start from a simple floor plan and change it until it looks like your home. Then put the thermometers where they are.") {}
                step("power", "Keep it running", "The history is recorded only while the app runs and the Mac is awake.") {
                    OpenAtLogin().toggleStyle(.switch).controlSize(.small).fixedSize()
                }
            }
            HStack {
                Button("Not now") { finish(drawing: false) }
                Spacer()
                Button("Draw your floor plan") { finish(drawing: true) }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
            }
            .controlSize(.large)
            Text(Legal.short).font(.caption).foregroundStyle(.tertiary)
        }
        .padding(24)
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(width: 520)
        .modifier(AsTallAsNeeded())
        .task { await listen() }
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
        if store.bluetooth != nil {
            step("thermometer.medium", "Find the thermometers", "They appear by themselves, with no pairing.") {}
        } else {
            VStack(alignment: .leading, spacing: 10) {
                step("thermometer.medium", title, hint) { ProgressView().controlSize(.small) }
                if !heard.isEmpty {
                    // Three rows, then it scrolls: the buttons stay on a
                    // small screen.
                    UpTo(height: 112) {
                        ScrollView {
                            VStack(spacing: 8) {
                                ForEach(Array(stride(from: 0, to: heard.count, by: 2)), id: \.self) { i in
                                    HStack(spacing: 8) {
                                        found(heard[i])
                                        if i + 1 < heard.count { found(heard[i + 1]) } else { Color.clear.frame(height: 1) }
                                    }
                                }
                            }
                        }
                    }
                    .padding(.leading, 44)
                }
            }
        }
    }

    private var title: String {
        switch heard.count {
        case 0: "Listening for thermometers…"
        case 1: "Found 1 thermometer, still listening…"
        default: "Found \(heard.count) thermometers, still listening…"
        }
    }

    private var hint: String {
        if !heard.isEmpty { return "Each goes by the four characters on its display. No need to wait for the rest: they are added as the app hears them." }
        return slow
            ? "Nothing yet. Check the batteries and bring one closer to this Mac. You can go on meanwhile: the app keeps listening."
            : "Keep them near this Mac. Each one shows up here as soon as the app hears it."
    }

    private func found(_ h: HeardSensor) -> some View {
        HStack(spacing: 8) {
            Text(h.sensor).font(.callout.monospaced().weight(.semibold))
            Spacer(minLength: 4)
            Text(String(format: "%.1f°  %.0f%%", h.temperature, h.humidity)).font(.callout).monospacedDigit().foregroundStyle(.secondary)
            done
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 8))
        .transition(.scale(scale: 0.9).combined(with: .opacity))
    }

    /// Asks every second what was heard, as long as the window is open.
    private func listen() async {
        var waited = 0
        while !Task.isCancelled {
            if store.bluetooth == nil, let now = await store.heardNow() {
                let fresh = now.filter { n in !heard.contains { $0.sensor == n.sensor } }
                withAnimation { heard = heard.map { old in now.first { $0.sensor == old.sensor } ?? old } + fresh }
                waited += 1
                slow = waited > 20
            }
            try? await Task.sleep(for: .seconds(1))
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
