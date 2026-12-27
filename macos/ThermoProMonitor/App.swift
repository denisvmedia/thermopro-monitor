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
