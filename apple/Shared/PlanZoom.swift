import SwiftUI

/// How close the plan is looked at, and which point of it is in the middle,
/// as parts of its width and height: it stays right when the view changes
/// its size.
struct PlanZoom: Equatable {
    static let whole = PlanZoom()
    static let closest = 6.0

    private(set) var scale = 1.0
    private(set) var center = UnitPoint.center

    init(scale: Double = 1, center: UnitPoint = .center) {
        self.scale = min(max(scale, 1), Self.closest)
        // The plan's edge never comes inside the view.
        let half = 0.5 / self.scale
        self.center = UnitPoint(x: min(max(center.x, half), 1 - half), y: min(max(center.y, half), 1 - half))
    }

    /// Closer or farther, with the point under the fingers in its place.
    func magnified(by factor: Double, at anchor: UnitPoint) -> PlanZoom {
        let next = min(max(scale * factor, 1), Self.closest)
        let x = center.x + (anchor.x - 0.5) * (1 / scale - 1 / next)
        let y = center.y + (anchor.y - 0.5) * (1 / scale - 1 / next)
        return PlanZoom(scale: next, center: UnitPoint(x: x, y: y))
    }

    /// Moved by a part of the view's width and height.
    func moved(x: Double, y: Double) -> PlanZoom {
        PlanZoom(scale: scale, center: UnitPoint(x: center.x - x / scale, y: center.y - y / scale))
    }

    /// Whether a point of the plan is in the view, away from its edge.
    func shows(_ p: UnitPoint) -> Bool {
        let half = 0.42 / scale
        return abs(p.x - center.x) <= half && abs(p.y - center.y) <= half
    }

    func centered(on p: UnitPoint) -> PlanZoom { PlanZoom(scale: scale, center: p) }
}
