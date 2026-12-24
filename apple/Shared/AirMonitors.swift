import SwiftUI

/// Which Temtop air monitors in range to read. Unlike a thermometer, one has
/// to be connected to, so each is chosen by hand.
struct AirMonitors: View {
    @Bindable var store: Store
    @State private var heard: [String] = []

    private var listed: [String] { Set(heard).union(store.airMonitors).sorted() }

    var body: some View {
        Group {
            ForEach(listed, id: \.self) { id in
                Toggle(isOn: Binding(get: { store.airMonitors.contains(id) }, set: { choose(id, $0) })) {
                    Text("Temtop C1+ \(id)")
                    if !heard.contains(id) { Text("Not in range") }
                }
            }
            if listed.isEmpty { Text("No Temtop C1+ in range.").foregroundStyle(.secondary) }
            Text("HeatPlan connects to a chosen monitor for a few seconds every five minutes to read its CO₂, temperature and humidity. The number is the end of its serial number. If the Temtop app is connected to it, HeatPlan has to wait.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .task {
            while !Task.isCancelled {
                heard = store.airMonitorsInRange
                try? await Task.sleep(for: .seconds(2))
            }
        }
    }

    private func choose(_ id: String, _ on: Bool) {
        if on { store.airMonitors.insert(id) } else { store.airMonitors.remove(id) }
    }
}
