import SwiftUI

/// How much of a phone's screen the chosen room takes: one line with its
/// readings under the whole plan, half of the screen, or all of it. The
/// person decides, and the app remembers.
enum SheetSize: String, CaseIterable {
    case small, half, full

    var title: String {
        switch self {
        case .small: "Readings only"
        case .half: "Half of the screen"
        case .full: "The whole screen"
        }
    }

    var larger: SheetSize { self == .small ? .half : .full }
    var smaller: SheetSize { self == .full ? .half : .small }
}

/// The chosen room or air conditioner over the plan. Its top line is
/// dragged up and down between the three sizes; a tap on it makes the panel
/// one step larger, and from the whole screen back to half.
struct DeviceSheet: View {
    @Binding var size: SheetSize
    /// The heights to choose from, for the space there is.
    let heights: [SheetSize: Double]
    @Environment(Store.self) private var store
    /// How far the finger has gone.
    @State private var way = 0.0

    private var smallest: Double { heights[.small] ?? 90 }
    private var height: Double {
        min(max((heights[size] ?? 0) - way, smallest), heights[.full] ?? .infinity)
    }

    var body: some View {
        Card(below: true) {
            VStack(spacing: 0) {
                line
                if height > smallest + 24 {
                    ScrollView { DeviceDetails().padding(.horizontal, 16).padding(.bottom, 16) }
                }
            }
        }
        .frame(height: height)
    }

    private var line: some View {
        VStack(spacing: 6) {
            Capsule().fill(.tertiary).frame(width: 40, height: 5).padding(.top, 7)
            HStack(spacing: 10) {
                DeviceTitle(readings: size == .small)
                Button {
                    store.device = nil
                } label: {
                    Image(systemName: "xmark")
                        .font(.body.weight(.semibold))
                        .frame(width: 44, height: 44)
                        .background(Color(uiColor: .tertiarySystemFill), in: Circle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Back to the list")
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 10)
        }
        .contentShape(Rectangle())
        .onTapGesture { change(to: size == .full ? .half : size.larger) }
        .gesture(drag)
        .accessibilityElement(children: .contain)
        .background {
            // For VoiceOver and Switch Control, which cannot drag.
            Color.clear
                .accessibilityElement()
                .accessibilityLabel("Size of the panel")
                .accessibilityValue(size.title)
                .accessibilityAdjustableAction { d in change(to: d == .increment ? size.larger : size.smaller) }
        }
    }

    private func change(to next: SheetSize) {
        withAnimation(.snappy) { (size, way) = (next, 0) }
    }

    private var drag: some Gesture {
        // The panel moves under the finger, so the way is the screen's.
        DragGesture(minimumDistance: 6, coordinateSpace: .global)
            .onChanged { way = $0.translation.height }
            .onEnded { g in
                // Where the swing would carry it.
                let end = (heights[size] ?? 0) - g.predictedEndTranslation.height
                change(to: SheetSize.allCases.min { abs((heights[$0] ?? 0) - end) < abs((heights[$1] ?? 0) - end) } ?? size)
            }
    }
}

/// What is chosen, and in the small panel its readings.
private struct DeviceTitle: View {
    let readings: Bool
    @Environment(Store.self) private var store

    var body: some View {
        if case .ac(let name) = store.device, let ac = store.scene?.airConditioners.first(where: { $0.name == name }) {
            title(ac.name, "Air conditioner")
            Text(ac.on ? (ac.cool ? "Cooling" : "On") : "Off").font(.title3.weight(.semibold))
                .opacity(readings ? 1 : 0)
        } else if case .sensor(let id) = store.device, let p = store.scene?.panel, p.sensor == id {
            title(p.name, [id, p.silent == true ? "silent" : nil, p.seen].compactMap { $0 }.joined(separator: ", "),
                  warning: p.silent == true)
            if readings {
                Text(p.humidity ?? "–").foregroundStyle(.secondary).monospacedDigit()
                Text(p.temperature.map { "\($0)°" } ?? "–")
                    .font(.system(.title, design: .rounded, weight: .semibold))
                    .monospacedDigit()
                    .contentTransition(.numericText())
            }
        } else {
            title("…", "")
        }
    }

    private func title(_ name: String, _ text: String, warning: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(name).font(.title3.weight(.semibold)).minimumScaleFactor(0.75)
            Text(text).font(.footnote).foregroundStyle(warning ? AnyShapeStyle(Palette.warn) : AnyShapeStyle(.secondary))
        }
        .lineLimit(1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}
