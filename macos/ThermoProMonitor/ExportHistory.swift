import SwiftUI
import UniformTypeIdentifiers

/// Saves the recorded history as a CSV file for a spreadsheet.
struct ExportHistory: View {
    @Environment(Store.self) private var store
    @State private var busy = false
    @State private var problem: String?

    var body: some View {
        LabeledContent("Recorded history") {
            VStack(alignment: .trailing) {
                HStack {
                    if busy { ProgressView().controlSize(.small) }
                    if store.full {
                        Button("Export as CSV…", action: save).disabled(busy || store.historyFile == nil)
                    } else {
                        FullVersionButton("Export as CSV…", locked: true)
                    }
                }
                if let problem { Text(problem).font(.caption).foregroundStyle(.red) }
            }
        }
    }

    private func save() {
        guard let file = store.historyFile else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.commaSeparatedText]
        panel.nameFieldStringValue = HistoryFile.name
        guard panel.runModal() == .OK, let url = panel.url else { return }
        (busy, problem) = (true, nil)
        Task {
            let result = await Task.detached { Result { try file.write(to: url) } }.value
            busy = false
            if case .failure(let e) = result { problem = Store.text(e) }
        }
    }
}
