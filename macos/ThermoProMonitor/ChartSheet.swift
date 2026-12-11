import SwiftUI

/// The chosen room's history over the main window, as the page's full
/// screen chart: tall charts with a time axis and the reading under the
/// pointer. Esc closes it.
struct ChartSheet: View {
    @Environment(Store.self) private var store

    var body: some View {
        @Bindable var store = store
        VStack(spacing: 14) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(store.scene?.panel?.name ?? "History").font(.title2.weight(.semibold))
                Text(store.scene?.panel?.sensor ?? "").foregroundStyle(.secondary)
                Spacer()
                Button("Done") { store.chartOpen = false }
                    .keyboardShortcut(.cancelAction)
            }
            HistoryChart(model: store.chart, range: $store.range, big: true)
        }
        .padding(20)
    }
}
