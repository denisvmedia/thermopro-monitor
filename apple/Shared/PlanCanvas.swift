import SwiftUI

/// Plan units to points on the screen: the drawing fit into the view, then
/// zoomed and moved with the fingers.
struct PlanTransform {
    let viewBox: [Double]
    let size: CGSize
    var margin: Double = 24
    var zoom: Double = 1
    var pan: CGSize = .zero

    var scale: Double {
        zoom * min((size.width - 2 * margin) / max(viewBox[2], 1), (size.height - 2 * margin) / max(viewBox[3], 1))
    }
    private var offset: CGPoint {
        CGPoint(x: (size.width - viewBox[2] * scale) / 2 + pan.width, y: (size.height - viewBox[3] * scale) / 2 + pan.height)
    }
    func view(_ p: CGPoint) -> CGPoint {
        CGPoint(x: (p.x - viewBox[0]) * scale + offset.x, y: (p.y - viewBox[1]) * scale + offset.y)
    }
    func plan(_ v: CGPoint) -> CGPoint {
        CGPoint(x: (v.x - offset.x) / scale + viewBox[0], y: (v.y - offset.y) / scale + viewBox[1])
    }
    func view(_ r: CGRect) -> CGRect {
        let a = view(r.origin)
        return CGRect(x: a.x, y: a.y, width: r.width * scale, height: r.height * scale)
    }
}

/// The drawing, and the drags that change it.
///
/// With a mouse, what is under the pointer is dragged at once. A finger
/// covers more and slips more easily, so there a tap picks, and a drag moves
/// only what is picked, or else the whole view.
struct PlanCanvas: View {
    let model: PlanEditorModel
    @State private var drag: Drag?
    @FocusState private var focused: Bool
    #if os(macOS)
    /// How far from a thing a press still means it, in points.
    private static let reach = (corner: 8.0, sensor: 11.0, edge: 6.0, margin: 0.0, still: 2.0)
    #else
    private static let reach = (corner: 24.0, sensor: 24.0, edge: 18.0, margin: 8.0, still: 6.0)
    /// The view, zoomed and moved with the fingers.
    @State private var zoom = 1.0
    @State private var pan = CGSize.zero
    @State private var pinch: (zoom: Double, pan: CGSize)?
    /// A finger that stays on a wall makes a corner.
    @State private var holding: Task<Void, Never>?
    /// Where the finger is while it moves something small.
    @State private var finger: CGPoint?
    @State private var corners = 0
    #endif

    private enum Drag {
        case room(String, start: PlanDoc, from: CGPoint)
        case corner(String, Int)
        case label(String, offset: CGSize)
        case sensor(String)
        case outline(start: [[Double]], from: CGPoint)
        case outlineCorner(Int)
        case picture(start: CGRect, from: CGPoint)
        case draw(from: CGPoint, to: CGPoint)
        /// The whole view, with a finger.
        case view(start: CGSize)
        case nothing
    }

    var body: some View {
        GeometryReader { geo in
            #if os(macOS)
            let t = PlanTransform(viewBox: model.viewBox, size: geo.size)
            Canvas { ctx, _ in draw(&ctx, t) }
                .contentShape(Rectangle())
                .gesture(dragGesture(t))
                .simultaneousGesture(SpatialTapGesture(count: 2).onEnded { v in doubleClick(t.plan(v.location), t) })
            #else
            let t = PlanTransform(viewBox: model.viewBox, size: geo.size, margin: 16, zoom: zoom, pan: pan)
            Canvas { ctx, _ in draw(&ctx, t) }
                .contentShape(Rectangle())
                .gesture(dragGesture(t))
                .simultaneousGesture(magnify(t))
                .overlay { magnifier(t) }
                .overlay(alignment: .bottomTrailing) {
                    if zoom != 1 || pan != .zero {
                        Button {
                            withAnimation(.snappy) { (zoom, pan) = (1, .zero) }
                        } label: {
                            Image(systemName: "arrow.down.right.and.arrow.up.left").frame(width: 44, height: 44)
                        }
                        .background(.regularMaterial, in: Circle())
                        .padding(8)
                        .accessibilityLabel("Show the whole plan")
                    }
                }
                .sensoryFeedback(.impact, trigger: corners)
            #endif
        }
        .clipped()
        .background(Platform.paper)
        .focusable()
        .focused($focused)
        .focusEffectDisabled()
        .onKeyPress(keys: [.delete, .deleteForward]) { _ in
            deletePicked()
            return .handled
        }
        .onKeyPress(.escape) {
            if model.drawing { model.drawing = false } else { model.pick = nil }
            return .handled
        }
    }

    // MARK: Drawing

    private func draw(_ ctx: inout GraphicsContext, _ t: PlanTransform) {
        let plan = model.plan
        let accent = Color.accentColor
        let vb = plan.viewBox
        // The drawing area and its grid.
        ctx.fill(Path(t.view(CGRect(x: vb[0], y: vb[1], width: vb[2], height: vb[3]))), with: .color(.primary.opacity(0.03)))
        let step = model.gridStep * 5
        if step * t.scale > 12 {
            var grid = Path()
            var x = (vb[0] / step).rounded(.up) * step
            while x <= vb[0] + vb[2] {
                grid.move(to: t.view(CGPoint(x: x, y: vb[1])))
                grid.addLine(to: t.view(CGPoint(x: x, y: vb[1] + vb[3])))
                x += step
            }
            var y = (vb[1] / step).rounded(.up) * step
            while y <= vb[1] + vb[3] {
                grid.move(to: t.view(CGPoint(x: vb[0], y: y)))
                grid.addLine(to: t.view(CGPoint(x: vb[0] + vb[2], y: y)))
                y += step
            }
            ctx.stroke(grid, with: .color(.primary.opacity(0.07)), lineWidth: 0.5)
        }
        if let pic = model.picture {
            var c = ctx
            c.opacity = model.pictureOpacity
            c.draw(Image(platform: pic), in: t.view(model.pictureRect))
        }
        // Rooms, then the outer walls over them.
        for r in plan.rooms {
            let path = polygon(r.cgPoints, t)
            let picked = model.pickedRoomID == r.id
            let fill: Color = picked ? accent.opacity(0.22) : (r.outside ? Color.blue.opacity(0.10) : Color.primary.opacity(0.07))
            ctx.fill(path, with: .color(fill))
            ctx.stroke(path, with: .color(picked ? accent : .primary.opacity(0.75)), lineWidth: picked ? 2 : 1.4)
        }
        let outline = plan.outline.map { CGPoint(x: $0[0], y: $0[1]) }
        if outline.count > 2 {
            ctx.stroke(polygon(outline, t), with: .color(model.outlinePicked ? accent : .primary), lineWidth: model.outlinePicked ? 5 : 3.5)
        }
        for r in plan.rooms {
            var c = ctx
            let at = t.view(r.labelPoint)
            c.translateBy(x: at.x, y: at.y)
            c.rotate(by: .degrees(r.labelAngle ?? 0))
            c.draw(Text(r.name).font(r.small ? .caption2 : .callout.weight(.semibold)).foregroundStyle(.primary.opacity(0.8)), at: .zero)
        }
        // The corners of the picked walls or room.
        if model.outlinePicked {
            for (k, p) in outline.enumerated() {
                let v = t.view(p)
                let dot = Path(CGRect(x: v.x - 5, y: v.y - 5, width: 10, height: 10))
                ctx.fill(dot, with: .color(model.pick == .outlineCorner(k) ? accent : .white))
                ctx.stroke(dot, with: .color(accent), lineWidth: 1.5)
            }
        }
        if let id = model.pickedRoomID, let r = model.room(id) {
            for (k, p) in r.cgPoints.enumerated() {
                let v = t.view(p)
                let dot = Path(ellipseIn: CGRect(x: v.x - 5, y: v.y - 5, width: 10, height: 10))
                ctx.fill(dot, with: .color(model.pick == .corner(id, k) ? accent : .white))
                ctx.stroke(dot, with: .color(accent), lineWidth: 1.5)
            }
        }
        // Thermometers on top.
        for (id, s) in model.doc.sensors.sorted(by: { $0.key < $1.key }) {
            guard let x = s.x, let y = s.y else { continue }
            let v = t.view(CGPoint(x: x, y: y))
            let picked = model.pick == .sensor(id)
            let dot = Path(ellipseIn: CGRect(x: v.x - 8, y: v.y - 8, width: 16, height: 16))
            ctx.fill(dot, with: .color(picked ? accent : Color(red: 0.95, green: 0.45, blue: 0.2)))
            ctx.stroke(dot, with: .color(.white), lineWidth: 2)
            var text = s.name ?? id
            if let h = model.heard(id) { text += String(format: "  %.1f°", h.temperature) } else { text += "  offline" }
            ctx.draw(Text(text).font(.caption.weight(.medium)), at: CGPoint(x: v.x, y: v.y + 17))
        }
        if case .draw(let a, let b) = drag {
            let r = t.view(CGRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y)))
            ctx.fill(Path(r), with: .color(accent.opacity(0.15)))
            ctx.stroke(Path(r), with: .color(accent), style: StrokeStyle(lineWidth: 1.5, dash: [5, 4]))
        }
    }

    private func polygon(_ pts: [CGPoint], _ t: PlanTransform) -> Path {
        var p = Path()
        p.addLines(pts.map(t.view))
        p.closeSubpath()
        return p
    }

    // MARK: Gestures

    /// The corner nearest to a point on the screen, within reach.
    private func corner(_ pts: [CGPoint], _ v: CGPoint, _ t: PlanTransform) -> Int? {
        pts.indices.map { ($0, Geometry.distance(t.view(pts[$0]), v)) }
            .filter { $0.1 < Self.reach.corner }
            .min { $0.1 < $1.1 }?.0
    }

    /// What is under a point on the screen, the topmost first.
    private func hit(_ v: CGPoint, _ t: PlanTransform) -> Drag {
        let p = t.plan(v)
        let outline = model.plan.outline.map { CGPoint(x: $0[0], y: $0[1]) }
        if model.outlinePicked, let k = corner(outline, v, t) { return .outlineCorner(k) }
        if let id = model.pickedRoomID, let r = model.room(id), let k = corner(r.cgPoints, v, t) { return .corner(id, k) }
        let sensors = model.doc.sensors.compactMap { id, s in
            s.x.flatMap { x in s.y.map { y in (id, Geometry.distance(t.view(CGPoint(x: x, y: y)), v)) } }
        }
        if let near = sensors.filter({ $0.1 < Self.reach.sensor }).min(by: { $0.1 < $1.1 }) { return .sensor(near.0) }
        for r in model.plan.rooms.reversed() {
            let l = t.view(r.labelPoint)
            let w = Double(r.name.count) * 4 + 8
            if abs(v.x - l.x) < w, abs(v.y - l.y) < 9 + Self.reach.margin {
                return .label(r.id, offset: CGSize(width: r.labelPoint.x - p.x, height: r.labelPoint.y - p.y))
            }
        }
        if nearEdge(outline, p, t) { return .outline(start: model.plan.outline, from: p) }
        if let id = model.doc.room(at: p) { return .room(id, start: model.doc, from: p) }
        if model.picture != nil { return .picture(start: model.pictureRect, from: p) }
        return .nothing
    }

    private func dragGesture(_ t: PlanTransform) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { g in
                focused = true
                #if os(macOS)
                model.free = NSEvent.modifierFlags.contains(.option)
                #else
                guard pinch == nil else { return }
                #endif
                if drag == nil {
                    let start = t.plan(g.startLocation)
                    if model.drawing {
                        let s = model.snapped(start, near: 8 / t.scale)
                        drag = .draw(from: s, to: s)
                    } else {
                        drag = hit(g.startLocation, t)
                        #if os(macOS)
                        pickFromDrag()
                        #else
                        tapped = drag
                        if !isPicked(drag) { drag = .view(start: pan) }
                        hold(start, t)
                        #endif
                    }
                }
                // A click without a move only picks.
                guard hypot(g.translation.width, g.translation.height) > Self.reach.still else { return }
                #if os(iOS)
                holding?.cancel()
                switch drag {
                case .corner, .outlineCorner, .sensor: finger = g.location
                default: finger = nil
                }
                #endif
                let p = t.plan(g.location)
                let near = 8 / t.scale
                switch drag {
                case .room(let id, let start, let from):
                    model.moveRoom(id, from: start, by: CGSize(width: p.x - from.x, height: p.y - from.y))
                case .corner(let id, let k):
                    model.moveCorner(id, k, to: model.snapped(p, near: near, skip: id))
                case .label(let id, let off):
                    model.moveLabel(id, to: CGPoint(x: p.x + off.width, y: p.y + off.height))
                case .sensor(let id):
                    model.moveSensor(id, to: p)
                case .outline(let start, let from):
                    model.moveOutline(from: start, by: CGSize(width: p.x - from.x, height: p.y - from.y))
                case .outlineCorner(let k):
                    model.moveOutlineCorner(k, to: model.snapped(p, near: near))
                case .picture(let r, let from):
                    model.pictureRect = r.offsetBy(dx: p.x - from.x, dy: p.y - from.y)
                case .draw(let a, _):
                    drag = .draw(from: a, to: model.snapped(p, near: near))
                case .view(let start):
                    #if os(iOS)
                    pan = CGSize(width: start.width + g.translation.width, height: start.height + g.translation.height)
                    #else
                    _ = start
                    #endif
                case .nothing, nil:
                    break
                }
            }
            .onEnded { g in
                let moved = hypot(g.translation.width, g.translation.height) > Self.reach.still
                #if os(iOS)
                holding?.cancel()
                finger = nil
                if !moved, !held, !model.drawing, pinch == nil {
                    drag = tapped
                    pickFromDrag()
                }
                tapped = nil
                held = false
                #endif
                switch drag {
                case .draw(let a, let b):
                    let r = CGRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y))
                    if r.width >= model.gridStep, r.height >= model.gridStep {
                        model.addRoom(r)
                        model.drawing = false
                    }
                case .nothing, .picture:
                    if !moved { model.pick = nil }
                default:
                    break
                }
                model.endChange()
                model.free = false
                drag = nil
            }
    }

    private func pickFromDrag() {
        switch drag {
        case .room(let id, _, _), .label(let id, _): model.pick = .room(id)
        case .corner(let id, let k): model.pick = .corner(id, k)
        case .sensor(let id): model.pick = .sensor(id)
        case .outline: model.pick = .outline
        case .outlineCorner(let k): model.pick = .outlineCorner(k)
        default: break
        }
    }

    #if os(iOS)
    /// What was under the finger when it came down.
    @State private var tapped: Drag?
    /// The finger stayed and made a corner.
    @State private var held = false

    private func isPicked(_ d: Drag?) -> Bool {
        switch d {
        case .corner, .outlineCorner, .picture: true
        case .room(let id, _, _), .label(let id, _): model.pickedRoomID == id
        case .sensor(let id): model.pick == .sensor(id)
        case .outline: model.outlinePicked
        default: false
        }
    }

    /// A finger that stays on a wall for half a second adds a corner there,
    /// and can drag it at once.
    private func hold(_ p: CGPoint, _ t: PlanTransform) {
        switch tapped {
        case .corner, .outlineCorner, .sensor: return
        default: break
        }
        holding = Task {
            try? await Task.sleep(for: .milliseconds(450))
            guard !Task.isCancelled, pinch == nil, addCorner(p, t) else { return }
            held = true
            corners += 1
            switch model.pick {
            case .corner(let id, let k): drag = .corner(id, k)
            case .outlineCorner(let k): drag = .outlineCorner(k)
            default: drag = .nothing
            }
        }
    }

    /// Two fingers zoom the view around the place between them.
    private func magnify(_ t: PlanTransform) -> some Gesture {
        MagnifyGesture(minimumScaleDelta: 0.02)
            .onChanged { g in
                if pinch == nil {
                    holding?.cancel()
                    finger = nil
                    model.endChange()
                    drag = .nothing
                    pinch = (zoom, pan)
                }
                guard let p = pinch else { return }
                let z = min(max(p.zoom * g.magnification, 0.6), 8)
                // The place under the fingers stays there.
                let k = z / p.zoom
                let x = g.startLocation.x - t.size.width / 2, y = g.startLocation.y - t.size.height / 2
                zoom = z
                pan = CGSize(width: x - (x - p.pan.width) * k, height: y - (y - p.pan.height) * k)
            }
            .onEnded { _ in
                pinch = nil
                drag = nil
                if zoom < 1 { withAnimation(.snappy) { (zoom, pan) = (1, .zero) } }
            }
    }

    /// The place under the finger, larger, above it.
    @ViewBuilder private func magnifier(_ t: PlanTransform) -> some View {
        if let finger {
            let d = 120.0, k = 1.8
            Canvas { ctx, _ in
                ctx.translateBy(x: d / 2 - finger.x * k, y: d / 2 - finger.y * k)
                ctx.scaleBy(x: k, y: k)
                draw(&ctx, t)
            }
            .background(Platform.paper)
            .frame(width: d, height: d)
            .clipShape(Circle())
            .overlay(Circle().stroke(.background, lineWidth: 3))
            .overlay(Circle().stroke(.primary.opacity(0.2), lineWidth: 1))
            .shadow(radius: 8, y: 3)
            // Beside the finger where there is no room above it.
            .position(x: finger.y > d + 20 ? min(max(finger.x, d / 2), t.size.width - d / 2) : finger.x + (finger.x > t.size.width / 2 ? -d : d),
                      y: max(finger.y - d * 0.85, d / 2))
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }
    #endif

    /// Whether a point is on a wall of a polygon, within a few points on
    /// the screen.
    private func nearEdge(_ pts: [CGPoint], _ p: CGPoint, _ t: PlanTransform, within reach: Double = Self.reach.edge) -> Bool {
        guard pts.count > 2 else { return false }
        return pts.indices.contains { k in
            Geometry.distance(t.view(Geometry.nearest(on: pts[k], pts[(k + 1) % pts.count], to: p)), t.view(p)) < reach
        }
    }

    /// A double click on a corner deletes it, so the two walls beside it
    /// become one.
    private func doubleClick(_ p: CGPoint, _ t: PlanTransform) {
        let outline = model.plan.outline.map { CGPoint(x: $0[0], y: $0[1]) }
        let v = t.view(p)
        if model.outlinePicked, let k = outline.firstIndex(where: { Geometry.distance(t.view($0), v) < 8 }) {
            model.deleteOutlineCorner(k)
            return
        }
        for id in [model.pickedRoomID].compactMap({ $0 }) + model.plan.rooms.reversed().map(\.id) {
            if let r = model.room(id), let k = r.cgPoints.firstIndex(where: { Geometry.distance(t.view($0), v) < 8 }) {
                if r.points.count > 3 { model.deleteCorner(id, k) }
                return
            }
        }
        _ = addCorner(p, t)
    }

    /// Adds a corner on the wall at a point: of the picked walls or room
    /// first. False when there is no wall.
    private func addCorner(_ p: CGPoint, _ t: PlanTransform) -> Bool {
        let outline = model.plan.outline.map { CGPoint(x: $0[0], y: $0[1]) }
        if model.outlinePicked, nearEdge(outline, p, t) {
            model.addOutlineCorner(at: p)
            return true
        }
        let rooms = [model.pickedRoomID].compactMap { $0 } + model.plan.rooms.reversed().map(\.id)
        for id in rooms {
            guard let r = model.room(id) else { continue }
            if nearEdge(r.cgPoints, p, t, within: max(Self.reach.edge, 8)) {
                model.addCorner(id, at: p)
                return true
            }
        }
        guard nearEdge(outline, p, t) else { return false }
        model.addOutlineCorner(at: p)
        return true
    }

    private func deletePicked() {
        switch model.pick {
        case .room(let id): model.deleteRoom(id)
        case .corner(let id, let k): model.deleteCorner(id, k)
        case .sensor(let id): model.unplace(id)
        case .outline: model.removeOutline()
        case .outlineCorner(let k): model.deleteOutlineCorner(k)
        case nil: break
        }
    }
}
