import CoreTransferable
import Foundation
import UniformTypeIdentifiers

/// The recorded history as a CSV file. It is written only when someone
/// takes it: a long history needs a while.
struct HistoryFile: Transferable {
    let monitor: Monitor
    let fahrenheit: Bool

    /// "HeatPlan 2026-12-11.csv"
    static var name: String { "HeatPlan \(Date.now.formatted(.iso8601.year().month().day())).csv" }

    func write(to url: URL) throws { _ = try monitor.exportCsv(path: url.path, fahrenheit: fahrenheit) }

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(exportedContentType: .commaSeparatedText) { file in
            let url = FileManager.default.temporaryDirectory.appendingPathComponent(name)
            try await Task.detached { try file.write(to: url) }.value
            return SentTransferredFile(url)
        }
    }
}
