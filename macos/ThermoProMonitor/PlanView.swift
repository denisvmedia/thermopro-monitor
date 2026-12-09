import SwiftUI

/// The floor plan, drawn as web/index.html draws it (drawHeat, drawPlan):
/// rooms, the blurred heat map clipped to each room, walls, names, air
/// conditioners and sensor pins. Sizes are in plan units, tuned on the page
/// for a 440 x 528 plan and scaled by `unit`.
struct PlanView: View {
    let scene: PlanScene
    var width: Double = 392
    var maxHeight: Double = 460
    /// Whether to mark the selected room; the summary in the menu bar panel does not.
    var showSelection = true
    var select: (String?) -> Void

    private var aspect: Double {
        let vb = scene.viewBox
        return vb[2] / max(vb[3], 1)
    }

    var body: some View {
        GeometryReader { geo in
            let m = Mapping(viewBox: scene.viewBox, size: geo.size)
            Canvas { ctx, _ in draw(&ctx, m) }
                .contentShape(Rectangle())
                .onTapGesture { p in select(roomAt(m.toPlan(p))) }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Floor plan")
                .accessibilityValue(scene.pins.map { "\($0.title): \($0.text)" }.joined(separator: ", "))
        }
        // A GeometryReader in a stack gets no height of its own: give the
        // plan the height its proportions need for the panel's width.
        .frame(width: width, height: min(width / aspect, maxHeight))
    }

    private func roomAt(_ p: CGPoint) -> String? {
        scene.rooms.last(where: { inside(p, $0.points) })?.id
    }

    private func draw(_ ctx: inout GraphicsContext, _ m: Mapping) {
        let unit = sqrt(scene.viewBox[2] * scene.viewBox[3] / (440 * 528))
        let placed = Set(scene.pins.compactMap(\.room))
        let cellW = scene.viewBox[2] / Double(max(scene.heat.cols, 1))
        let cellH = scene.viewBox[3] / Double(max(scene.heat.rows, 1))

        // Rooms with the heat map, clipped to each room.
        for room in scene.rooms {
            let path = m.path(room.points)
            ctx.fill(path, with: .color(Palette.roomFill))
            ctx.drawLayer { layer in
                layer.clip(to: path)
                if !placed.contains(room.id) {
                    let r = path.boundingRect
                    var hatch = Path()
                    var d = r.minX - r.height
                    while d < r.maxX + r.height {
                        hatch.move(to: CGPoint(x: d, y: r.minY))
                        hatch.addLine(to: CGPoint(x: d - r.height, y: r.maxY))
                        d += 7
                    }
                    layer.stroke(hatch, with: .color(.white.opacity(0.06)), lineWidth: 1.5)
                }
                layer.addFilter(.blur(radius: 5))
                for (k, cell) in scene.heat.cells.enumerated() {
                    guard let cell, cell.room == room.id else { continue }
                    let i = Double(k % scene.heat.cols), j = Double(k / scene.heat.cols)
                    // As on the page: each sample paints a square three
                    // cells wide around it, and the blur joins them.
                    let x = scene.viewBox[0] + (i - 1) * cellW, y = scene.viewBox[1] + (j - 1) * cellH
                    layer.fill(Path(m.rect(x, y, cellW * 3, cellH * 3)), with: .color(Color(css: cell.color)))
                }
            }
            if showSelection, room.selected {
                ctx.fill(path, with: .color(.white.opacity(0.08)))
            }
        }
        for room in scene.rooms {
            ctx.stroke(m.path(room.points), with: .color(Palette.wall), style: StrokeStyle(lineWidth: 2.4 * unit * m.scale, lineJoin: .round))
        }
        if !scene.outline.isEmpty {
            ctx.stroke(m.path(scene.outline), with: .color(Palette.wall), style: StrokeStyle(lineWidth: 6 * unit * m.scale, lineJoin: .round))
        }
        for room in scene.rooms {
            let size = (room.small ? 7 : 9) * unit * m.scale
            let color: Color = room.outside ? Color(css: "rgba(235,240,255,.85)") : Color(css: "rgba(10,18,28,.7)")
            let text = Text(room.name).font(.system(size: size, weight: .semibold)).foregroundStyle(color)
            var c = ctx
            c.translateBy(x: m.x(room.label[0]), y: m.y(room.label[1]))
            if room.labelAngle != 0 { c.rotate(by: .degrees(room.labelAngle)) }
            // The page's text sits on its baseline at the label point.
            c.draw(text, at: .zero, anchor: UnitPoint(x: 0.5, y: 0.75))
        }

        for ac in scene.airConditioners { drawAC(&ctx, ac, m, unit) }
        for pin in scene.pins { drawPin(&ctx, pin, m, unit) }
    }

    private func drawAC(_ ctx: inout GraphicsContext, _ ac: AirConditioner, _ m: Mapping, _ unit: Double) {
        var c = ctx
        c.translateBy(x: m.x(ac.at[0]), y: m.y(ac.at[1]))
        c.rotate(by: .degrees(ac.angle))
        c.scaleBy(x: unit * m.scale, y: unit * m.scale)
        if ac.past { c.opacity = 0.35 }
        if ac.on {
            for (dx, len) in [(-9.0, 24.0), (0, 30), (9, 24)] {
                var p = Path()
                p.move(to: CGPoint(x: dx, y: 6))
                p.addQuadCurve(to: CGPoint(x: dx + dx * 1.4, y: 6 + len), control: CGPoint(x: dx + dx * 0.6, y: 6 + len / 2))
                c.stroke(p, with: .color(ac.cool ? Palette.cool : Palette.warm), style: StrokeStyle(lineWidth: 1.6, lineCap: .round))
            }
        }
        let body = Path(roundedRect: CGRect(x: -16, y: -5, width: 32, height: 10), cornerRadius: 3)
        c.fill(body, with: .color(Color(hex: "#f4f7fb")))
        c.stroke(body, with: .color(Palette.wall), lineWidth: 1.2)
        c.fill(Path(ellipseIn: CGRect(x: 11 - 1.8, y: -1.8, width: 3.6, height: 3.6)), with: .color(ac.on ? Palette.ok : Palette.dim))
    }

    private func drawPin(_ ctx: inout GraphicsContext, _ pin: Pin, _ m: Mapping, _ unit: Double) {
        let selected = showSelection && pin.room != nil && scene.panel?.room == pin.room
        var c = ctx
        c.translateBy(x: m.x(pin.at[0]), y: m.y(pin.at[1]))
        c.scaleBy(x: unit * m.scale, y: unit * m.scale)
        let back: Color = selected ? .white : Color(css: pin.stale ? "rgba(40,48,60,.86)" : "rgba(10,16,26,.86)")
        c.fill(Path(roundedRect: CGRect(x: -28, y: -15, width: 56, height: 28), cornerRadius: 9), with: .color(back))
        c.fill(Path(ellipseIn: CGRect(x: -18 - 3.5, y: -1 - 3.5, width: 7, height: 7)), with: .color(Color(css: pin.dot)))
        let ink: Color = selected ? Palette.bg : (pin.stale ? Palette.muted : .white)
        let subInk: Color = selected ? Color(hex: "#4b5d73") : Color(hex: "#9fb3cb")
        c.draw(Text(pin.text).font(.system(size: 12, weight: .bold, design: .rounded)).monospacedDigit().foregroundStyle(ink),
               at: CGPoint(x: 5, y: 0), anchor: UnitPoint(x: 0.5, y: 0.8))
        c.draw(Text(pin.sub).font(.system(size: 7.5, weight: .semibold)).foregroundStyle(subInk),
               at: CGPoint(x: 5, y: 9), anchor: UnitPoint(x: 0.5, y: 0.8))
        if pin.lowBattery {
            var b = c
            b.translateBy(x: 24, y: -13)
            let dot = Path(ellipseIn: CGRect(x: -6.5, y: -6.5, width: 13, height: 13))
            b.fill(dot, with: .color(Palette.bad))
            b.stroke(dot, with: .color(Palette.bg), lineWidth: 1.5)
            b.stroke(Path(roundedRect: CGRect(x: -3.2, y: -1.8, width: 5.6, height: 3.6), cornerRadius: 0.8), with: .color(.white), lineWidth: 1)
            b.fill(Path(CGRect(x: 2.6, y: -0.8, width: 1, height: 1.6)), with: .color(.white))
        }
    }
}

/// From plan coordinates (the scene's view box) to the view and back.
struct Mapping {
    let viewBox: [Double]
    let scale: Double
    let dx: Double
    let dy: Double

    init(viewBox: [Double], size: CGSize) {
        self.viewBox = viewBox
        scale = min(size.width / max(viewBox[2], 1), size.height / max(viewBox[3], 1))
        dx = (size.width - viewBox[2] * scale) / 2
        dy = (size.height - viewBox[3] * scale) / 2
    }

    func x(_ v: Double) -> Double { dx + (v - viewBox[0]) * scale }
    func y(_ v: Double) -> Double { dy + (v - viewBox[1]) * scale }
    func rect(_ x0: Double, _ y0: Double, _ w: Double, _ h: Double) -> CGRect {
        CGRect(x: x(x0), y: y(y0), width: w * scale, height: h * scale)
    }
    func path(_ points: [[Double]]) -> Path {
        var p = Path()
        for (i, pt) in points.enumerated() {
            let q = CGPoint(x: x(pt[0]), y: y(pt[1]))
            if i == 0 { p.move(to: q) } else { p.addLine(to: q) }
        }
        p.closeSubpath()
        return p
    }
    func toPlan(_ p: CGPoint) -> CGPoint {
        CGPoint(x: viewBox[0] + (p.x - dx) / scale, y: viewBox[1] + (p.y - dy) / scale)
    }
}

/// Whether a point is inside a polygon (even-odd), as `inside` in the core.
func inside(_ p: CGPoint, _ poly: [[Double]]) -> Bool {
    var c = false
    var j = poly.count - 1
    for i in poly.indices {
        let (xi, yi, xj, yj) = (poly[i][0], poly[i][1], poly[j][0], poly[j][1])
        if (yi > p.y) != (yj > p.y), p.x < (xj - xi) * (p.y - yi) / (yj - yi) + xi { c.toggle() }
        j = i
    }
    return c
}
