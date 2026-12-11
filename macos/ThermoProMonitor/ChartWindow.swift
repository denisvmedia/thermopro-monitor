import SwiftUI

/// The chosen room's history in a window of its own, as the page's full
/// screen chart: tall charts with a time axis and the reading under the
/// pointer. The window can go full screen; Esc closes it.
struct ChartWindow: View {
    static let id = "chart"
    @Environment(Store.self) private var store

    var body: some View {
        @Bindable var store = store
        Group {
            if store.chart.sensor != nil {
                HistoryChart(model: store.chart, range: $store.range, big: true)
                    .padding(20)
            } else {
                ContentUnavailableView("No room chosen", systemImage: "chart.xyaxis.line",
                                       description: Text("Choose a thermometer in the main window."))
            }
        }
        .frame(minWidth: 640, minHeight: 440)
        .navigationTitle(store.scene?.panel?.name ?? "History")
        .navigationSubtitle(store.scene?.panel?.sensor ?? "")
    }
}
