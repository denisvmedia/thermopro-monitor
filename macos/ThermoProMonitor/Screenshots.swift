import SwiftUI

/// What the pictures have of the full version: all of it, or with
/// `-snapshotFree YES` the free version with the example home, which has
/// only four thermometers, so two are shown. Only a debug build takes
/// pictures of the full version without the purchase.
@MainActor
enum Pictures {
    #if DEBUG
    static let screen = UserDefaults.standard.string(forKey: "snapshot")
    static let free = screen != nil && UserDefaults.standard.bool(forKey: "snapshotFree")
    #else
    static let screen: String? = nil
    static let free = false
    #endif
    static var full: Bool? { screen.map { _ in !free } }
    static var limit: Int? { free ? 2 : nil }
}

/// Shows the window or the menu bar panel for a screenshot:
/// `-snapshot <any> -snapshotScreen window` (or `popover`, `editor` for
/// the floor plan editor, `chart` for a room's history, `tips` for the tips of
/// the home, `settings`, there with `-settingsTab weather` or another tab,
/// `full` for the purchase, or `welcome`) opens it once
/// the scene is ready and prints `window <number>` for `screencapture -l`, or
/// `region x,y,w,h` for `screencapture -R`. A
/// picture the app took of itself would leave out the system's materials
/// and lists, so `macos/scripts/screenshots.sh` takes it from the screen.
enum Screenshots {
    static var kind: String? { UserDefaults.standard.string(forKey: "snapshotScreen") }

    @MainActor private static var shown = false

    @MainActor
    static func show(_ store: Store) {
        // The scene comes again on every refresh.
        guard !shown else { return }
        shown = true
        switch kind {
        case "popover": popover(store)
        case "editor": window(PlanEditorWindow.id)
        case "chart": window(MainWindow.id) { store.chartOpen = true }
        case "tips": window(MainWindow.id) { store.card = .home }
        case "about": window(AboutWindow.id, resize: false)
        case "welcome": window(WelcomeWindow.id, resize: false)
        case "settings", "full": window("com_apple_SwiftUI_Settings", resize: false)
        default: window(MainWindow.id)
        }
    }

    /// A window, opened by the menu bar label at launch.
    @MainActor
    private static func window(_ id: String, resize: Bool = true, then: @escaping @MainActor () -> Void = {}) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) {
            guard let w = NSApp.windows.first(where: { $0.identifier?.rawValue.hasPrefix(id) == true && $0.isVisible })
            else { return report(nil) }
            // `-snapshotSize 1280x700`: another size, such as a small screen's.
            let size = (UserDefaults.standard.string(forKey: "snapshotSize") ?? "1320x840").split(separator: "x").compactMap { Double($0) }
            if resize, size.count == 2 { w.setFrame(NSRect(x: 80, y: 80, width: size[0], height: size[1]), display: true) }
            // Above everything: macOS may refuse to activate the app, and a
            // covered window does not draw.
            w.level = .floating
            NSApp.activate()
            w.makeKeyAndOrderFront(nil)
            // Once the window has its size.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { then() }
            DispatchQueue.main.asyncAfter(deadline: .now() + 2) { report(w.attachedSheet ?? w) }
        }
    }

    /// The panel under the menu bar icon. A menu bar extra opens only on a
    /// real mouse press, so the same content goes into a panel of the same
    /// material at the same place, and the picture is the region from the
    /// menu bar down, with the real icon in it.
    @MainActor
    private static func popover(_ store: Store) {
        guard let button = NSApp.windows.lazy
            .filter({ String(describing: type(of: $0)).contains("StatusBar") })
            .compactMap({ $0.contentView.flatMap(statusButton) }).first,
            let item = button.window?.frame, let screen = NSScreen.screens.first
        else { return report(nil) }
        let host = NSHostingView(rootView: Popover().environment(store))
        let size = host.fittingSize
        let glass = NSVisualEffectView(frame: NSRect(origin: .zero, size: size))
        glass.material = .popover
        glass.state = .active
        glass.blendingMode = .behindWindow
        glass.wantsLayer = true
        glass.layer?.cornerRadius = 12
        glass.layer?.masksToBounds = true
        host.frame = glass.bounds
        glass.addSubview(host)
        let menuBar = screen.frame.maxY - screen.visibleFrame.maxY
        let x = min(max(item.midX - size.width / 2, screen.frame.minX + 8), screen.frame.maxX - size.width - 8)
        let frame = NSRect(x: x, y: screen.frame.maxY - menuBar - 6 - size.height, width: size.width, height: size.height)
        let panel = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.level = .popUpMenu
        panel.contentView = glass
        panel.orderFrontRegardless()
        keep = panel
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) {
            // From the top of the screen, in the top-left points of
            // `screencapture -R`, with a margin for the shadow.
            let left = min(frame.minX, item.minX) - 24
            let right = max(frame.maxX, item.maxX) + 24
            let bottom = screen.frame.maxY - frame.minY + 24
            print("region \(Int(left)),0,\(Int(right - left)),\(Int(bottom))")
            fflush(stdout)
        }
    }

    @MainActor private static var keep: NSPanel?

    private static func statusButton(_ view: NSView) -> NSStatusBarButton? {
        if let b = view as? NSStatusBarButton { return b }
        return view.subviews.lazy.compactMap(statusButton).first
    }

    @MainActor
    private static func report(_ w: NSWindow?) {
        print(w.map { "window \($0.windowNumber)" } ?? "window none")
        fflush(stdout)
    }
}

/// Opens the main window at launch for `-snapshotScreen window`: the menu
/// bar label is the one view that exists at launch.
struct ScreenshotOpener: ViewModifier {
    let store: Store
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings

    func body(content: Content) -> some View {
        content.task {
            if Pictures.free { store.showDemo(true) }
            if Screenshots.kind == "window" {
                openWindow(id: MainWindow.id)
            } else if Screenshots.kind == "editor" {
                openWindow(id: PlanEditorWindow.id)
            } else if Screenshots.kind == "chart" {
                openWindow(id: MainWindow.id)
            } else if Screenshots.kind == "welcome" {
                openWindow(id: WelcomeWindow.id)
            } else if Screenshots.kind == "about" {
                openWindow(id: AboutWindow.id)
            } else if Screenshots.kind == "settings" || Screenshots.kind == "full" {
                openSettings()
            }
        }
    }
}
