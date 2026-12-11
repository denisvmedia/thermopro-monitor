import SwiftUI

/// The widgets in all sizes with new, old and no readings, for the
/// screenshots: `-picture widgets`.
struct WidgetPictures: View {
    @Environment(Store.self) private var store
    @State private var data: WidgetData?

    var body: some View {
        GeometryReader { geo in
            VStack(spacing: 14) {
                set("New", state(age: 60))
                set("Old", state(age: 26 * 3600))
                set("None", nil)
            }
            // All three on one screen.
            .scaleEffect(0.68, anchor: .top)
            .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
        }
        .background(Color(uiColor: .systemGroupedBackground))
        .task {
            while data == nil {
                if let m = store.monitor { data = try? WidgetData.read(m, server: nil, fahrenheit: store.degrees == .fahrenheit) }
                try? await Task.sleep(for: .milliseconds(200))
            }
            // For Widgets/example.json.
            try? data?.scene.write(to: FileManager.default.temporaryDirectory.appendingPathComponent("widgets-example.json"), atomically: true, encoding: .utf8)
        }
    }

    private func state(age: TimeInterval) -> WidgetState? {
        guard var d = data else { return nil }
        d.seen = d.seen.mapValues { _ in Date.now.timeIntervalSince1970 - age }
        return WidgetState(d)
    }

    /// The sizes are those of a 6.1-inch iPhone.
    private func set(_ name: String, _ state: WidgetState?) -> some View {
        let now = Date.now
        return VStack(spacing: 8) {
            Text(name).font(.headline)
            PlanContent(state: state, now: now).modifier(Frame(width: 338, height: 158))
            HStack(spacing: 12) {
                RoomContent(state: state, sensor: state == nil ? nil : "9C0D", now: now).modifier(Frame(width: 158, height: 158))
                VStack(alignment: .leading, spacing: 8) {
                    LockContent(state: state, now: now, shape: .line).font(.footnote)
                    HStack {
                        LockContent(state: state, now: now, shape: .circle).frame(width: 64, height: 64).background(.black.opacity(0.2), in: Circle())
                        Spacer()
                    }
                    LockContent(state: state, now: now, shape: .rectangle).frame(width: 160, height: 66)
                }
                .padding(8)
                .foregroundStyle(.white)
                .background(Color(hex: "#31506e"), in: RoundedRectangle(cornerRadius: 16))
            }
        }
    }

    private struct Frame: ViewModifier {
        let width: Double
        let height: Double
        func body(content: Content) -> some View {
            content.padding(16).frame(width: width, height: height)
                .background(Color(uiColor: .systemBackground), in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        }
    }
}
