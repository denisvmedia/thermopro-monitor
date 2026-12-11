import SwiftUI
import UIKit

/// Fingers over both plots, the counterpart of the Mac's mouse: one finger
/// shows a moment, two zoom and move in time, a double tap steps back. On
/// an iPad a trackpad's pointer and scrolling work as on the Mac.
struct ChartInput: UIViewRepresentable {
    static let hint = "Touch and drag to read a moment. Pinch to see more or less time, and drag with two fingers to move in time. Double-tap to step back. Tap a series to hide it."

    let model: ChartModel
    /// Only the Mac has a key that closes the chart.
    let closes: Bool
    let moved: (CGPoint?) -> Void

    func makeUIView(context _: Context) -> TouchView { TouchView() }

    func updateUIView(_ v: TouchView, context _: Context) {
        v.model = model
        v.moved = moved
    }

    final class TouchView: UIView, UIGestureRecognizerDelegate {
        var model: ChartModel?
        var moved: (CGPoint?) -> Void = { _ in }
        private var leaving: Task<Void, Never>?
        private let drag = UIPanGestureRecognizer()
        private let hold = UILongPressGestureRecognizer()
        private let pinch = UIPinchGestureRecognizer()
        private var pinchedFrom = 0.0

        override init(frame: CGRect) {
            super.init(frame: frame)
            isMultipleTouchEnabled = true
            let finger = [NSNumber(value: UITouch.TouchType.direct.rawValue), NSNumber(value: UITouch.TouchType.pencil.rawValue)]

            drag.addTarget(self, action: #selector(dragged))
            drag.maximumNumberOfTouches = 1
            hold.addTarget(self, action: #selector(dragged))
            hold.minimumPressDuration = 0.2
            pinch.addTarget(self, action: #selector(pinched))
            let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
            let twice = UITapGestureRecognizer(target: self, action: #selector(tappedTwice))
            twice.numberOfTapsRequired = 2
            let hover = UIHoverGestureRecognizer(target: self, action: #selector(hovered))
            let scroll = UIPanGestureRecognizer(target: self, action: #selector(scrolled))
            scroll.allowedScrollTypesMask = .all
            scroll.allowedTouchTypes = []
            for g in [drag, hold, tap, twice] { g.allowedTouchTypes = finger + [NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)] }
            for g in [drag, hold, pinch, tap, twice, hover, scroll] as [UIGestureRecognizer] {
                g.delegate = self
                addGestureRecognizer(g)
            }
        }

        required init?(coder _: NSCoder) { nil }

        private var width: Double { max(1, bounds.width - PlotSides.left - PlotSides.right) }
        private func part(_ x: Double) -> Double { min(1, max(0, (x - PlotSides.left) / width)) }

        /// A drag up or down belongs to the page around the chart.
        override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
            guard g === drag else { return super.gestureRecognizerShouldBegin(g) }
            let v = drag.velocity(in: self)
            return abs(v.x) > abs(v.y)
        }

        func gestureRecognizer(_ a: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith b: UIGestureRecognizer) -> Bool {
            // The two that show a moment hand over to each other.
            (a === drag && b === hold) || (a === hold && b === drag)
        }

        private func show(_ p: CGPoint) {
            leaving?.cancel()
            moved(p)
            model?.hover(part(p.x))
        }

        /// The reading stays a moment after the finger is gone.
        private func leave() {
            leaving?.cancel()
            leaving = Task { [weak self] in
                try? await Task.sleep(for: .seconds(2))
                guard !Task.isCancelled, let self else { return }
                moved(nil)
                model?.hover(nil)
            }
        }

        @objc private func dragged(_ g: UIGestureRecognizer) {
            switch g.state {
            case .began, .changed: if pinch.state == .possible || pinch.state == .failed { show(g.location(in: self)) }
            default: leave()
            }
        }

        @objc private func tapped(_ g: UITapGestureRecognizer) {
            show(g.location(in: self))
            leave()
        }

        @objc private func tappedTwice() { model?.stepBack() }

        @objc private func pinched(_ g: UIPinchGestureRecognizer) {
            let x = part(g.location(in: self).x)
            switch g.state {
            case .began:
                leaving?.cancel()
                moved(nil)
                model?.hover(nil)
                pinchedFrom = x
                model?.panBegan(x)
            case .changed:
                // With one finger gone the middle jumps: wait for the end.
                if g.numberOfTouches > 1 { model?.pinched(scale: g.scale, from: pinchedFrom, to: x) }
            default:
                model?.panEnded()
            }
        }

        @objc private func hovered(_ g: UIHoverGestureRecognizer) {
            switch g.state {
            case .began, .changed: show(g.location(in: self))
            default:
                moved(nil)
                model?.hover(nil)
            }
        }

        @objc private func scrolled(_ g: UIPanGestureRecognizer) {
            let d = g.translation(in: self)
            g.setTranslation(.zero, in: self)
            model?.scrolled(dx: -d.x, dy: -d.y, at: part(g.location(in: self).x), width: width)
        }
    }
}
