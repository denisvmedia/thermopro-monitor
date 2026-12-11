import SwiftUI

/// Choosing a thermopro-monitor server in the settings: an address is kept
/// only after the server has passed a check. Each app draws its own form
/// around it.
@MainActor @Observable
final class ServerChoice {
    static let guide = URL(string: "https://github.com/denisvmedia/thermopro-monitor#set-up-a-server")!

    var url = "" {
        didSet {
            guard url != oldValue else { return }
            problem = nil
            if url != checked { found = nil }
        }
    }
    private(set) var problem: String?
    private(set) var found: ServerInfo?
    private(set) var checking = false
    private var checked: String?
    @ObservationIgnored private var check: Task<Void, Never>?

    /// The address on screen is the one in use.
    func inUse(_ store: Store) -> Bool { store.source == .server && url == store.serverURL }

    func connect(_ store: Store) {
        guard !checking, !inUse(store) else { return }
        problem = nil
        checking = true
        let typed = url
        check = Task {
            let result: Result<ServerInfo, Error>
            do { result = .success(try await store.useServer(typed)) } catch { result = .failure(error) }
            // Stopped by the person: nothing was kept.
            guard !Task.isCancelled else { return }
            checking = false
            switch result {
            case .success(let info):
                checked = info.url
                url = info.url
                found = info
            case .failure(let e):
                problem = Store.text(e)
            }
        }
    }

    func stop() {
        check?.cancel()
        check = nil
        checking = false
    }

    func clearProblem() { problem = nil }

    /// What the checked server has, as a sentence.
    var summary: String? {
        found.map { s in
            func count(_ n: UInt32, _ what: String) -> String { "\(n) \(what)\(n == 1 ? "" : "s")" }
            let parts = [count(s.thermometers, "thermometer"), s.airConditioners.map { count($0, "air conditioner") }].compactMap { $0 }
            return "Connected: \(parts.joined(separator: ", "))."
        }
    }
}
