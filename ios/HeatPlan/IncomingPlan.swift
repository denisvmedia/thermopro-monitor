import SwiftUI

struct IncomingPlan {
    static let replacement = "This replaces your local plan and names. Your history stays."

    let data: Data
    let doc: PlanDoc

    init(_ data: Data) throws {
        self.data = data
        try checkConfig(json: String(decoding: data, as: UTF8.self))
        doc = try PlanDoc.decode(data)
    }

    init(file: URL) throws {
        let scoped = file.startAccessingSecurityScopedResource()
        defer { if scoped { file.stopAccessingSecurityScopedResource() } }
        try self.init(Data(contentsOf: file))
    }

    var contents: String {
        let rooms = doc.plan?.rooms.count ?? 0
        let sensors = doc.sensors.count
        return "\(rooms) room\(rooms == 1 ? "" : "s") and \(sensors) thermometer\(sensors == 1 ? "" : "s")."
    }

    @MainActor func use(in store: Store) throws {
        try store.useConfig(data)
        store.useBluetooth()
        store.showDemo(false)
        store.welcomeDone()
    }
}

extension View {
    func confirmPlan(_ plan: Binding<IncomingPlan?>, message: String, use: @escaping (IncomingPlan) -> Void) -> some View {
        confirmationDialog("Use this plan?",
                           isPresented: Binding(get: { plan.wrappedValue != nil }, set: { if !$0 { plan.wrappedValue = nil } }),
                           titleVisibility: .visible, presenting: plan.wrappedValue) { incoming in
            Button("Use it") { use(incoming) }
            Button("Cancel", role: .cancel) {}
        } message: { incoming in
            Text("\(incoming.contents) \(message)")
        }
    }
}

struct PlanImportPrompt: ViewModifier {
    @Binding var plan: IncomingPlan?
    @Binding var problem: String?
    @Environment(Store.self) private var store

    func body(content: Content) -> some View {
        content
            .confirmPlan($plan, message: store.source == .server
                         ? "This switches to Bluetooth. \(IncomingPlan.replacement)"
                         : IncomingPlan.replacement) { incoming in
                do { try incoming.use(in: store) } catch { problem = Store.text(error) }
            }
            .alert("Could not open the plan",
                   isPresented: Binding(get: { problem != nil }, set: { if !$0 { problem = nil } }),
                   presenting: problem) { _ in
                Button("OK", role: .cancel) {}
            } message: { Text($0) }
    }
}
