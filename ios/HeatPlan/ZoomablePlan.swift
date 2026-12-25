import SwiftUI

/// The plan under the fingers: two bring it closer, one moves it then. A
/// tap still chooses a room.
struct ZoomablePlan: View {
    let scene: PlanScene
    let width: Double
    let maxHeight: Double
    let device: Device?
    /// Kept by the screen: the plan moves between its arrangements.
    @Binding var zoom: PlanZoom
    @Binding var card: ComfortCard?
    var advised = true
    let select: (Device) -> Void
    @State private var pinchedFrom: PlanZoom?
    /// The zoom and the finger's way when this drag began to count.
    @State private var draggedFrom: (zoom: PlanZoom, way: CGSize)?

    var body: some View {
        PlanView(scene: scene, width: width, maxHeight: maxHeight, device: device, zoom: zoom, advised: advised, card: $card, select: select)
            .accessibilityRepresentation { PlanForVoiceOver(scene: scene) }
            .clipped()
            .contentShape(Rectangle())
            .overlay {
                GeometryReader { geo in
                    // Only to know the size; the gestures are the plan's.
                    Color.clear.allowsHitTesting(false).onAppear { size = geo.size }.onChange(of: geo.size) { size = geo.size }
                }
            }
            .gesture(drag, including: zoom == .whole ? .subviews : .all)
            .simultaneousGesture(pinch)
            .overlay(alignment: .bottomTrailing) {
                if zoom != .whole {
                    Button {
                        zoom = .whole
                    } label: {
                        Image(systemName: "arrow.down.right.and.arrow.up.left")
                            .fontWeight(.semibold)
                            .frame(width: 44, height: 44)
                            .background(.regularMaterial, in: Circle())
                    }
                    .buttonStyle(.plain)
                    .padding(8)
                    .accessibilityLabel("Show the whole plan")
                }
            }
            // A room chosen in the list comes into view.
            .onChange(of: device, initial: true) { if zoom != .whole, let p = place, !zoom.shows(p) { zoom = zoom.centered(on: p) } }
            // Another plan starts whole.
            .onChange(of: scene.viewBox) { zoom = .whole }
    }

    @State private var size = CGSize(width: 1, height: 1)

    private var place: UnitPoint? {
        let at: [Double]? = switch device {
        case .sensor(let id): scene.pins.first { $0.sensor == id }?.at
        case .ac(let name): scene.airConditioners.first { $0.name == name }?.at
        case nil: nil
        }
        let box = scene.viewBox
        guard let at, box[2] > 0, box[3] > 0 else { return nil }
        return UnitPoint(x: (at[0] - box[0]) / box[2], y: (at[1] - box[1]) / box[3])
    }

    private var pinch: some Gesture {
        MagnifyGesture()
            .onChanged { g in
                let from = pinchedFrom ?? zoom
                pinchedFrom = from
                draggedFrom = nil
                zoom = from.magnified(by: g.magnification, at: g.startAnchor)
            }
            .onEnded { _ in
                pinchedFrom = nil
                // A finger that stays goes on from here.
                draggedFrom = nil
            }
    }

    private var drag: some Gesture {
        DragGesture(minimumDistance: 8)
            .onChanged { g in
                guard pinchedFrom == nil else { return }
                let from = draggedFrom ?? (zoom, g.translation)
                draggedFrom = from
                zoom = from.zoom.moved(x: (g.translation.width - from.way.width) / max(size.width, 1),
                                       y: (g.translation.height - from.way.height) / max(size.height, 1))
            }
            .onEnded { _ in draggedFrom = nil }
    }
}
