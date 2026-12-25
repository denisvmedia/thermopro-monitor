import AppKit
import SwiftUI

/// Mouse and trackpad controls for the floor plan in the main window.
struct ZoomablePlan: View {
    let scene: PlanScene
    let width: Double
    let maxHeight: Double
    let device: Device?
    @Binding var card: ComfortCard?
    var advised = true
    let select: (Device) -> Void
    @State private var zoom = PlanZoom.whole
    @GestureState private var translation = CGSize.zero

    private var height: Double {
        let box = scene.viewBox
        return min(width * max(box[3], 1) / max(box[2], 1), maxHeight)
    }

    var body: some View {
        plan
            .background {
                PlanPointerEvents(handle: handlePointerEvent)
                    .allowsHitTesting(false)
            }
            .gesture(drag, including: zoom.scale > 1 ? .all : .subviews)
            .overlay(alignment: .bottomTrailing) {
                if zoom.scale > 1 {
                    Button {
                        zoom = .whole
                    } label: {
                        Label("Show the whole plan", systemImage: "arrow.down.right.and.arrow.up.left")
                            .labelStyle(.iconOnly)
                    }
                    .buttonStyle(.bordered)
                    .help("Show the whole plan")
                    .padding(8)
                }
            }
            .help("Scroll to zoom. Drag or scroll sideways to move the zoomed plan.")
            .onChange(of: scene.viewBox) { zoom = .whole }
    }

    @ViewBuilder private var plan: some View {
        let plan = PlanView(scene: scene, width: width, maxHeight: maxHeight, device: device,
                            zoom: moved(by: translation), advised: advised, card: $card, select: select)
        if zoom.scale > 1 { plan.clipped() }
        else { plan }
    }

    private var drag: some Gesture {
        DragGesture(minimumDistance: 6)
            .updating($translation) { value, state, _ in state = value.translation }
            .onEnded { value in zoom = moved(by: value.translation) }
    }

    private func moved(by distance: CGSize) -> PlanZoom {
        zoom.moved(x: distance.width / max(width, 1), y: distance.height / max(height, 1))
    }

    private func handlePointerEvent(_ event: NSEvent, at anchor: UnitPoint) -> Bool {
        let next: PlanZoom
        if event.type == .magnify {
            next = zoom.magnified(by: 1 + event.magnification, at: anchor)
        } else {
            let x = event.scrollingDeltaX
            let y = event.scrollingDeltaY
            let horizontal = event.modifierFlags.contains(.shift) || abs(x) > abs(y)
            if horizontal {
                let pixels = event.hasPreciseScrollingDeltas ? 1.0 : 24.0
                next = moved(by: CGSize(width: (x == 0 ? y : x) * pixels, height: 0))
            } else {
                let sensitivity = event.hasPreciseScrollingDeltas ? 0.008 : 0.18
                next = zoom.magnified(by: exp(y * sensitivity), at: anchor)
            }
        }
        guard next != zoom else { return false }
        zoom = next
        return true
    }
}

/// Watches scroll and pinch events in this view's visible area. The drawing
/// and its pins continue to receive clicks and drags through SwiftUI.
private struct PlanPointerEvents: NSViewRepresentable {
    let handle: (NSEvent, UnitPoint) -> Bool

    func makeNSView(context: Context) -> Surface { Surface() }

    func updateNSView(_ view: Surface, context: Context) { view.handle = handle }

    static func dismantleNSView(_ view: Surface, coordinator: ()) { view.stopMonitoring() }

    final class Surface: NSView {
        var handle: (NSEvent, UnitPoint) -> Bool = { _, _ in false }
        private var monitor: Any?
        override var isFlipped: Bool { true }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stopMonitoring()
            guard window != nil else { return }
            monitor = NSEvent.addLocalMonitorForEvents(matching: [.scrollWheel, .magnify]) { [weak self] event in
                let handled = MainActor.assumeIsolated { self?.accepts(event) ?? false }
                return handled ? nil : event
            }
        }

        private func accepts(_ event: NSEvent) -> Bool {
            guard let window, !isHiddenOrHasHiddenAncestor else { return false }
            let location: CGPoint
            if event.window === window {
                location = event.locationInWindow
            } else if event.window == nil, window.isKeyWindow {
                location = window.convertPoint(fromScreen: event.locationInWindow)
            } else {
                return false
            }
            let p = convert(location, from: nil)
            guard bounds.contains(p), visibleRect.contains(p) else { return false }
            let point = UnitPoint(x: (p.x - bounds.minX) / bounds.width, y: (p.y - bounds.minY) / bounds.height)
            return handle(event, point)
        }

        func stopMonitoring() {
            if let monitor { NSEvent.removeMonitor(monitor) }
            monitor = nil
        }
    }
}
