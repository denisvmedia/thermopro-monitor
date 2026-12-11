import SwiftUI

/// The thermometers as they are heard for the first time, for the welcome.
@MainActor @Observable
final class Listening {
    /// In the order they were heard, so a row keeps its place.
    private(set) var heard: [HeardSensor] = []
    private var slow = false

    var title: String {
        switch heard.count {
        case 0: "Listening for thermometers…"
        case 1: "Found 1 thermometer, still listening…"
        default: "Found \(heard.count) thermometers, still listening…"
        }
    }

    var hint: String {
        if !heard.isEmpty { return "Each goes by the four characters on its display. No need to wait for the rest: they are added as the app hears them." }
        return slow
            ? "Nothing yet. Check the batteries and bring one closer to \(Platform.device). You can go on meanwhile: the app keeps listening."
            : "Keep them near \(Platform.device). Each one shows up here as soon as the app hears it."
    }

    /// Asks every second what was heard, as long as the welcome is open.
    func listen(to store: Store) async {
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
}
