import SwiftUI

/// The app as the screenshots need it, from launch arguments:
/// `-picture home|humidity|room|chart|editor|settings|welcome|ac|outside|widgets|free|buy` shows
/// that screen with the example home. `outside` needs a server with the weather. `ios/scripts/screenshots.sh` uses it.
@MainActor
enum Pictures {
    static let screen = UserDefaults.standard.string(forKey: "picture")
    /// The pictures have the full version, but for `free` and `buy`.
    static var full: Bool? { screen.map { $0 != "free" && $0 != "buy" } }
    /// The example has only four thermometers, so `free` shows two.
    static var limit: Int? { screen == "free" ? 2 : nil }

    static var plan: PlanDoc {
        guard let b64 = UserDefaults.standard.string(forKey: "pictureConfig"), let data = Data(base64Encoded: b64) else { return PlanDoc() }
        return (try? PlanDoc.decode(data)) ?? PlanDoc()
    }

    /// Before the first view.
    static func prepare() {
        if screen != nil { UIView.setAnimationsEnabled(false) }
    }

    /// Leaves a file once the screen is complete, for the script to see.
    private static func tell(_ store: Store) async {
        while screen != "welcome", store.scene == nil || (store.device != nil && store.device?.isSensor == true && store.scene?.panel == nil) {
            try? await Task.sleep(for: .milliseconds(200))
        }
        // The chart opens late, and its data comes after it.
        try? await Task.sleep(for: .seconds(screen == "chart" ? 8 : screen == "outside" ? 6 : 4))
        try? Data().write(to: FileManager.default.temporaryDirectory.appendingPathComponent("picture-ready"))
    }

    static func start(_ store: Store) {
        guard let screen else { return }
        Task { await tell(store) }
        guard screen != "welcome" else { return }
        // With a server from `-source` and `-serverURL` the example stays out.
        if store.source == .local { store.showDemo(true) }
        switch screen {
        case "humidity": store.layer = "h"
        case "room", "chart":
            store.device = .sensor("9C0D")
            if screen == "chart" {
                DispatchQueue.main.asyncAfter(deadline: .now() + 3) {
                    store.chartOpen = true
                    store.chart.hover(0.7)
                }
            }
        case "ac": store.device = .ac("Living room")
        case "outside": DispatchQueue.main.asyncAfter(deadline: .now() + 3) { store.card = .outdoor }
        default: break
        }
    }
}

private extension Device {
    var isSensor: Bool { if case .sensor = self { true } else { false } }
}
