import SwiftUI

/// Makes a window that is larger than its screen fit on it: a window's
/// first size, or one kept from a larger display, can be too much for a
/// small laptop.
struct KeepOnScreen: NSViewRepresentable {
    func makeNSView(context _: Context) -> NSView { Probe() }
    func updateNSView(_: NSView, context _: Context) {}

    private final class Probe: NSView {
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            // After SwiftUI has given the window its size.
            DispatchQueue.main.async { [weak self] in
                guard let w = self?.window, let room = w.screen?.visibleFrame ?? NSScreen.main?.visibleFrame,
                      !w.styleMask.contains(.fullScreen), !room.contains(w.frame) else { return }
                var f = w.frame
                f.size.width = min(f.width, room.width)
                f.size.height = min(f.height, room.height)
                f.origin.x = min(max(f.minX, room.minX), room.maxX - f.width)
                f.origin.y = min(max(f.minY, room.minY), room.maxY - f.height)
                w.setFrame(f, display: true)
            }
        }
    }
}

/// As tall as the content, up to a limit; more than that scrolls, if the
/// content is something that scrolls.
struct UpTo: Layout {
    let height: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache _: inout ()) -> CGSize {
        guard let s = subviews.first?.sizeThatFits(.init(width: proposal.width, height: nil)) else { return .zero }
        return CGSize(width: s.width, height: min(s.height, height))
    }

    func placeSubviews(in bounds: CGRect, proposal _: ProposedViewSize, subviews: Subviews, cache _: inout ()) {
        subviews.first?.place(at: bounds.origin, proposal: .init(bounds.size))
    }
}

/// The settings show everything at once where the screen has room for it.
struct AsTallAsNeeded: ViewModifier {
    func body(content: Content) -> some View {
        UpTo(height: (NSScreen.main?.visibleFrame.height ?? 800) - 60) { content }
    }
}
