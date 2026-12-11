import WebKit

extension Store {
    /// Forgets the settings, the plan, the names and the sign-in, and the
    /// recorded history too if asked, and shows the welcome again.
    func reset(history: Bool) {
        WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {
            MainActor.assumeIsolated { self.startOver(history: history) }
        }
    }
}
