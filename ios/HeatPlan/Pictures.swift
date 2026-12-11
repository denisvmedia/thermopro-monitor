import SwiftUI

/// The app as the screenshots need it, from launch arguments:
/// `-picture home|humidity|room|chart|editor|settings|welcome|ac` shows
/// that screen with the example home. `ios/scripts/screenshots.sh` uses it.
@MainActor
enum Pictures {
    static let screen = UserDefaults.standard.string(forKey: "picture")

    static var plan: PlanDoc {
        guard let b64 = UserDefaults.standard.string(forKey: "pictureConfig"), let data = Data(base64Encoded: b64) else { return PlanDoc() }
        return (try? PlanDoc.decode(data)) ?? PlanDoc()
    }

    /// Before the first view.
    static func prepare() {
        if screen != nil { UIView.setAnimationsEnabled(false) }
    }

    static func start(_ store: Store) {
        guard let screen else { return }
        // A simulator cannot be turned from the command line.
        if UserDefaults.standard.bool(forKey: "pictureLandscape"),
           let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene {
            scene.requestGeometryUpdate(.iOS(interfaceOrientations: .landscapeRight))
        }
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
        default: break
        }
    }
}
