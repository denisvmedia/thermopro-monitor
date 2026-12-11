import AppKit
import SwiftUI

/// The mouse over both plots. SwiftUI has no scroll wheel, no middle button
/// and no click count while dragging, so an AppKit view takes the events.
struct ChartInput: NSViewRepresentable {
    static let hint = "Drag over the chart to zoom into a span. Scroll to see more or less around the pointer. Scroll sideways, hold Shift, or drag with the middle button to move in time. Double-click to step back. Click a series to hide it. Esc closes the chart."

    let model: ChartModel
    /// Esc closes the window, as it closes the page's full screen chart.
    let closes: Bool
    let moved: (CGPoint?) -> Void

    func makeNSView(context: Context) -> MouseView { MouseView() }

    func updateNSView(_ v: MouseView, context: Context) {
        v.model = model
        v.closes = closes
        v.moved = moved
    }

    static func dismantleNSView(_ v: MouseView, coordinator: ()) { v.stopKeys() }

    final class MouseView: NSView {
        var model: ChartModel?
        var closes = false
        var moved: (CGPoint?) -> Void = { _ in }
        private var keys: Any?

        override var isFlipped: Bool { true }
        override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
        override var mouseDownCanMoveWindow: Bool { false }

        private var width: CGFloat { max(1, bounds.width - PlotSides.left - PlotSides.right) }
        private func part(_ e: NSEvent) -> Double {
            min(1, max(0, (convert(e.locationInWindow, from: nil).x - PlotSides.left) / width))
        }

        override func updateTrackingAreas() {
            super.updateTrackingAreas()
            trackingAreas.forEach(removeTrackingArea)
            addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .cursorUpdate, .activeInActiveApp, .inVisibleRect], owner: self))
        }

        override func cursorUpdate(with event: NSEvent) { NSCursor.crosshair.set() }

        override func mouseMoved(with e: NSEvent) {
            moved(convert(e.locationInWindow, from: nil))
            model?.hover(part(e))
        }

        override func mouseEntered(with e: NSEvent) { mouseMoved(with: e) }

        override func mouseExited(with e: NSEvent) {
            moved(nil)
            model?.hover(nil)
        }

        override func mouseDown(with e: NSEvent) {
            if e.clickCount == 2 { model?.stepBack() } else { model?.dragBegan(part(e)) }
        }

        override func mouseDragged(with e: NSEvent) { model?.dragged(part(e)) }

        override func mouseUp(with e: NSEvent) {
            moved(convert(e.locationInWindow, from: nil))
            model?.dragEnded(part(e), width: width)
        }

        // The middle button is number 2.
        override func otherMouseDown(with e: NSEvent) {
            guard e.buttonNumber == 2 else { return super.otherMouseDown(with: e) }
            model?.panBegan(Double(e.locationInWindow.x / width))
            NSCursor.closedHand.set()
        }

        override func otherMouseDragged(with e: NSEvent) { model?.panned(Double(e.locationInWindow.x / width)) }

        override func otherMouseUp(with e: NSEvent) {
            model?.panEnded()
            NSCursor.crosshair.set()
            mouseMoved(with: e)
        }

        override func scrollWheel(with e: NSEvent) {
            // Points from a trackpad, lines from a wheel: browsers count 40
            // points to a line.
            let k = e.hasPreciseScrollingDeltas ? 1.0 : 40.0
            var dx = -e.scrollingDeltaX * k, dy = -e.scrollingDeltaY * k
            if e.modifierFlags.contains(.shift), dx == 0 { (dx, dy) = (dy, 0) }
            model?.scrolled(dx: dx, dy: dy, at: part(e), width: width)
        }

        // A browser gives a page a pinch as a scroll.
        override func magnify(with e: NSEvent) {
            model?.scrolled(dx: 0, dy: -e.magnification * 500, at: part(e), width: width)
        }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stopKeys()
            guard window != nil else { return }
            keys = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] e in
                let esc = e.keyCode == 53, number = e.windowNumber
                let mine = MainActor.assumeIsolated { () -> Bool in
                    guard esc, let self, self.closes, let w = self.window, w.windowNumber == number else { return false }
                    w.close()
                    return true
                }
                return mine ? nil : e
            }
        }

        func stopKeys() {
            if let keys { NSEvent.removeMonitor(keys) }
            keys = nil
        }
    }
}
