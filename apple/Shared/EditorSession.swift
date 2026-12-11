import Foundation

/// The plan editor and the app around it: where the config comes from,
/// what is heard meanwhile, and keeping the result.
extension PlanEditorModel {
    /// The config this app uses now, or an empty one.
    static func current() -> PlanDoc {
        (try? Data(contentsOf: Store.configFile)).flatMap { try? PlanDoc.decode($0) } ?? PlanDoc()
    }

    /// The thermometers heard now, for the list, every few seconds.
    func listen(to store: Store) async {
        struct Known: Decodable {
            struct Sensor: Decodable { let sensor: String }
            let sensors: [Sensor]
        }
        while !Task.isCancelled {
            if let now = await store.heardNow() { hear(now) }
            if let data = await store.answer("/api/sensors"), let a = try? JSONDecoder().decode(Known.self, from: data) {
                recorded = Set(a.sensors.map(\.sensor))
            }
            try? await Task.sleep(for: .seconds(3))
        }
    }

    /// Keeps the plan and the names as this app's config, and deletes the
    /// thermometers the person deleted.
    func keep(in store: Store) async throws {
        let data = try doc.json()
        try checkConfig(json: String(decoding: data, as: UTF8.self))
        let gone = doc.deleted
        for id in gone { try await store.forget(id) }
        try store.useConfig(data)
        recorded.subtract(gone)
        markSaved()
    }
}
