import Foundation

/// `licenses.json`, which `scripts/licenses.py` writes on every build from
/// what is linked into the app.
struct Licenses: Decodable {
    struct Component: Decodable, Identifiable {
        let name: String
        let version: String
        let license: String
        let url: String
        /// The number of its text in `texts`.
        let text: Int
        var id: String { "\(name) \(version)" }
    }

    let app: String
    let components: [Component]
    let texts: [String]

    static func load() -> Licenses? {
        Bundle.main.url(forResource: "licenses", withExtension: "json")
            .flatMap { try? Data(contentsOf: $0) }
            .flatMap { try? JSONDecoder().decode(Licenses.self, from: $0) }
    }
}
