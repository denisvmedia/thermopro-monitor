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
    @State private var editAfterWelcome = false
    @State private var incoming: IncomingPlan?
    @State private var importError: String?

    private var welcomes: Bool { store.firstRun && !store.demo && Pictures.screen != "widgets" }
    private var welcomeInSheet: Bool { welcomes && UIDevice.current.userInterfaceIdiom == .pad }

    var body: some View {
        Group {
            if Pictures.screen == "widgets" {
                WidgetPictures()
            } else if welcomes, !welcomeInSheet {
                WelcomeScreen { editing = true }
            } else {
                Home(editing: $editing)
                    .sheet(isPresented: Binding(get: { welcomeInSheet }, set: { _ in }), onDismiss: {
                        if editAfterWelcome {
                            editAfterWelcome = false
                            editing = true
                        }
                    }) {
                        WelcomeScreen { editAfterWelcome = true }
                            .modifier(PlanImportPrompt(plan: $incoming, problem: $importError))
                            .interactiveDismissDisabled()
                    }
            }
        }
        .onOpenURL { url in
            if url.isFileURL {
                do {
                    incoming = try IncomingPlan(file: url)
                } catch {
                    importError = "\(url.lastPathComponent) is not a plan: \(Store.text(error))"
                }
            } else if let sensor = WidgetLink.sensor(url), !store.demo {
                store.device = .sensor(sensor)
            }
        }
        .modifier(PlanImportPrompt(plan: welcomeInSheet ? .constant(nil) : $incoming,
                                   problem: welcomeInSheet ? .constant(nil) : $importError))
        .onAppear {
            store.windowOpen = true
            Pictures.start(store)
        }
    }
}
