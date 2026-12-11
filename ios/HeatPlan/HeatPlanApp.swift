import SwiftUI

@main
struct HeatPlanApp: App {
    @State private var store = Store()
    @State private var purchase = Purchase()
    @Environment(\.scenePhase) private var phase

    init() { Pictures.prepare() }

    var body: some Scene {
        WindowGroup {
            Root()
                .environment(store)
                .environment(purchase)
                .onAppear { purchase.follow(store) }
                .preferredColorScheme(store.appearance.scheme)
                // A tap on a widget.
                .onOpenURL { url in
                    if let sensor = WidgetLink.sensor(url), !store.demo { store.device = .sensor(sensor) }
                }
        }
        .onChange(of: phase) { old, now in
            switch now {
            case .background:
                // A little time to finish the write.
                let task = UIApplication.shared.beginBackgroundTask()
                store.pause { UIApplication.shared.endBackgroundTask(task) }
            case .active where old != .active:
                store.resume()
            default:
                break
            }
        }
    }
}

extension Appearance {
    var scheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }
}

/// The welcome at the first start, then the plan.
struct Root: View {
    @Environment(Store.self) private var store
    @State private var editing = false

    var body: some View {
        Group {
            if Pictures.screen == "widgets" {
                WidgetPictures()
            } else if store.firstRun, !store.demo {
                WelcomeScreen { editing = true }
            } else {
                Home(editing: $editing)
            }
        }
        .onAppear {
            store.windowOpen = true
            Pictures.start(store)
        }
    }
}
