import SwiftUI

/// The floor plan, drawn as web/index.html draws it (drawHeat, drawPlan):
/// rooms, the blurred heat map clipped to each room (the blur lets a
/// neighbor's warmth flow a little past the wall, as on the page), walls,
/// names, air
/// conditioners. Sizes are in plan units, tuned on the page for a 440 x 528
/// plan and scaled by `unit`. The sensor pins are views over the drawing, so
/// they get the system's material, shadow and tooltip.
struct PlanView: View {
    let scene: PlanScene
    var width: Double = 392
    var maxHeight: Double = 460
    /// The chosen device, marked on the plan; the summary in the menu bar
    /// panel marks none.
    var device: Device?
    /// The part of the plan to show.
    var zoom = PlanZoom.whole
    /// How small and how large the readings may get with the plan, and the
    /// smallest size of the rooms' names: a phone's plan is small, its text
    /// must not be.
    #if os(macOS)
    var pins = 0.8...1.25
    var names = 0.0
    #else
    var pins = 1.12...1.45
    var names = 11.0
    #endif
    /// Whether the rooms have their names: a widget is too small for them.
    var named = true
    /// Whether the rooms show how they feel. Not for the last readings of a
    /// server that does not answer.
    var advised = true
    /// The open card of a room; without it a tap on a badge is a tap on the
    /// room.
    var card: Binding<ComfortCard?>?
    var select: (Device) -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var aspect: Double {
        let vb = scene.viewBox
        return vb[2] / max(vb[3], 1)
    }

    var body: some View {
        GeometryReader { geo in
            let m = Mapping(viewBox: scene.viewBox, size: geo.size, zoom: zoom)
            // A pin out of view must not take a tap there.
            let near = CGRect(origin: .zero, size: geo.size).insetBy(dx: -30, dy: -20)
            let k = min(max(sqrt(scene.viewBox[2] * scene.viewBox[3] / (440 * 528)) * m.scale, pins.lowerBound), pins.upperBound)
            ZStack(alignment: .topLeading) {
                Canvas { ctx, size in draw(&ctx, m, size) }
                    .contentShape(Rectangle())
                    .onTapGesture { p in
                        // An air conditioner, or else the room's thermometer,
                        // as a click on a room does on the page. The room
                        // itself is not marked.
                        if let ac = acAt(p, m) {
                            select(.ac(ac))
                        } else if let room = scene.rooms.last(where: { inside(m.toPlan(p), $0.points) }),
                                  let pin = scene.pins.first(where: { $0.room == room.id }) {
                            select(.sensor(pin.sensor))
                        }
                    }
                acLayer(m)
                ForEach(scene.pins.filter { near.contains(CGPoint(x: m.x($0.at[0]), y: m.y($0.at[1]))) }) { pin in
                    PinView(pin: pin, selected: device == .sensor(pin.sensor))
                        .scaleEffect(k)
                        .position(x: m.x(pin.at[0]), y: m.y(pin.at[1]))
                        .onTapGesture { select(.sensor(pin.sensor)) }
                }
                if named, advised { badges(m, near) }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Floor plan")
            .accessibilityValue((scene.pins.map { "\($0.title): \($0.text)" } + scene.rooms.compactMap { room in
                !advised ? nil : room.comfort.flatMap { $0.level == "unknown" ? nil : "\(room.name): \($0.title)" }
            }).joined(separator: ", "))
        }
        // A GeometryReader in a stack gets no height of its own: give the
        // plan the height its proportions need for the panel's width.
        .frame(width: width, height: min(width / aspect, maxHeight))
    }

    /// How each room feels, next to its name.
    private func badges(_ m: Mapping, _ near: CGRect) -> some View {
        let unit = sqrt(scene.viewBox[2] * scene.viewBox[3] / (440 * 528)) * m.scale
        let k = min(max(unit, 1), 1.45)
        // On a small plan the badge and the name are larger than drawn, so
        // they need more room between them.
        let grown = 11 * (k - unit) + max(0, names - 9 * unit)
        return badges(m, near, k, grown)
    }

    private func badges(_ m: Mapping, _ near: CGRect, _ k: Double, _ grown: Double) -> some View {
        ForEach(scene.rooms.filter { $0.comfort?.at.map { near.contains(CGPoint(x: m.x($0[0]), y: m.y($0[1]))) } ?? false }) { room in
            if let comfort = room.comfort, let at = comfort.at {
                ComfortBadge(comfort: comfort)
                    .scaleEffect(k)
                    .onTapGesture {
                        if let card {
                            card.wrappedValue = .room(room.id)
                        } else if let pin = scene.pins.first(where: { $0.room == room.id }) {
                            select(.sensor(pin.sensor))
                        }
                    }
                    .popover(isPresented: card?.shows(.room(room.id)) ?? .constant(false)) {
                        ComfortPopover(scene: scene, card: .room(room.id))
                    }
                    .position(place(at, awayFrom: room.label, by: max(0, grown), m))
            }
        }
    }

    private func place(_ at: [Double], awayFrom label: [Double], by grown: Double, _ m: Mapping) -> CGPoint {
        let (x, y) = (m.x(at[0]), m.y(at[1])), (dx, dy) = (at[0] - label[0], at[1] - label[1])
        let far = hypot(dx, dy)
        return far > 0 ? CGPoint(x: x + dx / far * grown, y: y + dy / far * grown) : CGPoint(x: x, y: y)
    }

    /// The air conditioner under a point of the view, with some room
    /// around its small body.
    private func acAt(_ p: CGPoint, _ m: Mapping) -> String? {
        let unit = sqrt(scene.viewBox[2] * scene.viewBox[3] / (440 * 528)) * m.scale
        return scene.airConditioners.first { ac in
            hypot(p.x - m.x(ac.at[0]), p.y - m.y(ac.at[1])) < max(22 * unit, 14)
        }?.name
    }

    private func draw(_ ctx: inout GraphicsContext, _ m: Mapping, _ area: CGSize) {
        let unit = sqrt(scene.viewBox[2] * scene.viewBox[3] / (440 * 528))
        // Up close the walls grow slower than the rooms.
        let wall = unit * m.scale / sqrt(zoom.scale)
        let placed = Set(scene.pins.compactMap(\.room))
        let heat = HeatPicture.image(for: scene).map { Image(decorative: $0, scale: 1).resizable().interpolation(.high) }

        // Rooms with the heat map, clipped to each room.
        for room in scene.rooms {
            let path = m.path(room.points)
            // The page's dark room color under the heat: the colors keep
            // their strength in both appearances.
            ctx.fill(path, with: .color(Palette.roomFill))
            ctx.drawLayer { layer in
                layer.clip(to: path)
                // The samples as a small picture, scaled up smoothly.
                if let heat {
                    layer.drawLayer { h in
                        h.addFilter(.saturation(1.2))
                        h.draw(heat, in: m.rect(scene.viewBox[0], scene.viewBox[1], scene.viewBox[2], scene.viewBox[3]))
                    }
                }
                // A room without a sensor: its colors are a guess, so it is
                // hatched.
                if !placed.contains(room.id) {
                    let r = path.boundingRect
                    var hatch = Path()
                    var d = r.minX - r.height
                    while d < r.maxX + r.height {
                        hatch.move(to: CGPoint(x: d, y: r.minY))
                        hatch.addLine(to: CGPoint(x: d - r.height, y: r.maxY))
                        d += 7
                    }
                    layer.stroke(hatch, with: .color(.white.opacity(0.12)), lineWidth: 1.5)
                }
            }
        }
        for room in scene.rooms {
            ctx.stroke(m.path(room.points), with: .color(Palette.wall), style: StrokeStyle(lineWidth: 2.4 * wall, lineJoin: .round))
        }
        if !scene.outline.isEmpty {
            ctx.stroke(m.path(scene.outline), with: .color(Palette.wall), style: StrokeStyle(lineWidth: 6 * wall, lineJoin: .round))
        }
        for room in scene.rooms where named {
            let plain = (room.small ? 7 : 9) * unit * m.scale
            var size = max(plain, room.small ? names * 0.85 : names)
            if size > plain {
                // Larger than the drawing has it, but not past the walls.
                let box = m.path(room.points).boundingRect
                let wide = ctx.resolve(Text(room.name).font(.system(size: size, weight: .semibold))).measure(in: CGSize(width: 1000, height: 100)).width
                let space = (abs(room.labelAngle) == 90 ? box.height : box.width) - 8
                if wide > space { size = max(plain, size * space / wide) }
            }
            let color: Color = room.outside ? Color(css: "rgba(235,240,255,.85)") : Color(css: "rgba(10,18,28,.7)")
            let text = Text(room.name).font(.system(size: size, weight: .semibold)).foregroundStyle(color)
            var c = ctx
            c.translateBy(x: m.x(room.label[0]), y: m.y(room.label[1]))
            if room.labelAngle != 0 { c.rotate(by: .degrees(room.labelAngle)) }
            // The page's text sits on its baseline at the label point.
            c.draw(text, at: .zero, anchor: UnitPoint(x: 0.5, y: 0.75))
            if zoom.scale > 1 { sign(room, color, &ctx, m, area) }
        }

    }

    /// Up close, a room whose name and reading are out of view has them in
    /// the middle of the part that is in view.
    private func sign(_ room: Room, _ color: Color, _ ctx: inout GraphicsContext, _ m: Mapping, _ size: CGSize) {
        let view = CGRect(origin: .zero, size: size).insetBy(dx: 12, dy: 10)
        let pin = scene.pins.first { $0.room == room.id }
        guard !view.contains(CGPoint(x: m.x(room.label[0]), y: m.y(room.label[1]))),
              !(pin.map { view.contains(CGPoint(x: m.x($0.at[0]), y: m.y($0.at[1]))) } ?? false) else { return }
        let part = m.path(room.points).boundingRect.intersection(view)
        let at = CGPoint(x: part.midX, y: part.midY)
        let text = ctx.resolve(Text([room.name, pin?.text].compactMap { $0 }.joined(separator: "  "))
            .font(.system(size: 13, weight: .semibold)).foregroundStyle(color))
        let needs = text.measure(in: CGSize(width: 1000, height: 100))
        guard !part.isNull, part.width > needs.width + 8, part.height > needs.height + 4, inside(m.toPlan(at), room.points) else { return }
        ctx.draw(text, at: at)
    }

    /// The air conditioners, over the drawing: the airflow of one that is
    /// on moves, as on the page (1.2 s per 20 units of dash). It is an
    /// animated shape, so only these lines redraw.
    private func acLayer(_ m: Mapping) -> some View {
        let unit = sqrt(scene.viewBox[2] * scene.viewBox[3] / (440 * 528))
        // As on the page, at an earlier moment an air conditioner shows
        // faded and without airflow.
        return ZStack {
            ForEach(scene.airConditioners.filter { $0.on && !$0.past && !Self.stillLife }) { ac in
                AirFlow(ac: ac, transform: CGAffineTransform(translationX: m.x(ac.at[0]), y: m.y(ac.at[1]))
                    .rotated(by: ac.angle * .pi / 180)
                    .scaledBy(x: unit * m.scale, y: unit * m.scale), scale: unit * m.scale,
                    moving: !reduceMotion)
            }
            Canvas { ctx, _ in for ac in scene.airConditioners { drawAC(&ctx, ac, m, unit) } }
        }
        .allowsHitTesting(false)
    }

    /// A snapshot is drawn by ImageRenderer, which leaves out AppKit views:
    /// there the airflow is drawn still, into the canvas. Widgets have none
    /// either.
    static let stillLife = Bundle.main.bundlePath.hasSuffix(".appex") || UserDefaults.standard.string(forKey: "snapshot") != nil && !UserDefaults.standard.bool(forKey: "snapshotLive")

    private func drawAC(_ ctx: inout GraphicsContext, _ ac: AirConditioner, _ m: Mapping, _ unit: Double) {
        var c = ctx
        c.translateBy(x: m.x(ac.at[0]), y: m.y(ac.at[1]))
        c.rotate(by: .degrees(ac.angle))
        c.scaleBy(x: unit * m.scale, y: unit * m.scale)
        if ac.past { c.opacity = 0.35 }
        if ac.on, !ac.past, Self.stillLife {
            c.stroke(AirFlow.lines(), with: .color(ac.cool ? Palette.cool : Palette.warm),
                     style: StrokeStyle(lineWidth: 2.2, lineCap: .round, dash: [3, 7]))
        }
        let body = Path(roundedRect: CGRect(x: -16, y: -5, width: 32, height: 10), cornerRadius: 3)
        c.fill(body, with: .color(Color(hex: "#f4f7fb")))
        c.stroke(body, with: .color(device == .ac(ac.name) ? Color.accentColor : Palette.wall), lineWidth: device == .ac(ac.name) ? 2.6 : 1.2)
        c.fill(Path(ellipseIn: CGRect(x: 11 - 1.8, y: -1.8, width: 3.6, height: 3.6)), with: .color(ac.on ? Palette.ok : .gray))
    }
}

/// A sensor's reading on the plan.
struct PinView: View {
    let pin: Pin
    let selected: Bool

    var body: some View {
        HStack(spacing: 5) {
            Circle()
                .fill(Color(css: pin.dot))
                .frame(width: 7, height: 7)
                .overlay(Circle().stroke(.white.opacity(0.6), lineWidth: 0.5))
            VStack(spacing: -1) {
                Text(pin.text)
                    .font(.system(size: 12, weight: .bold, design: .rounded))
                    .monospacedDigit()
                    .contentTransition(.numericText())
                    .foregroundStyle(selected ? Color(hex: "#0e1622") : pin.stale ? Color(hex: "#8ea3bd") : .white)
                Text(pin.sub)
                    .font(.system(size: 8, weight: .semibold))
                    .monospacedDigit()
                    .foregroundStyle(selected ? Color(hex: "#4b5d73") : Color(hex: "#9fb3cb"))
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 4)
        // As on the page: a dark pin, and a white one for the chosen room.
        .background(selected ? Color.white : pin.stale ? Color(css: "rgba(40,48,60,.86)") : Color(css: "rgba(10,16,26,.86)"), in: Capsule())
        .overlay(alignment: .topTrailing) {
            if pin.lowBattery {
                Image(systemName: "battery.0percent")
                    .font(.system(size: 8, weight: .bold))
                    .foregroundStyle(.white)
                    .padding(3)
                    .background(Palette.bad, in: Circle())
                    .offset(x: 6, y: -6)
                    .help("Battery low")
            }
        }
        .shadow(color: .black.opacity(0.2), radius: 3, y: 1)
        .animation(.snappy, value: pin.text)
        .help(pin.title)
    }
}

/// From plan coordinates (the scene's view box) to the view and back.
struct Mapping {
    let viewBox: [Double]
    let scale: Double
    let dx: Double
    let dy: Double

    init(viewBox: [Double], size: CGSize, zoom: PlanZoom = .whole) {
        self.viewBox = viewBox
        scale = zoom.scale * min(size.width / max(viewBox[2], 1), size.height / max(viewBox[3], 1))
        dx = size.width / 2 - viewBox[2] * scale * zoom.center.x
        dy = size.height / 2 - viewBox[3] * scale * zoom.center.y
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

/// The heat map as a picture, made off the main thread (see Store.build).
enum HeatPicture {
    private static let cache = HeatCache()

    /// The heat map as an image, one pixel per sample. The samples are
    /// smoothed as values, counting only the cells that have one, and each
    /// pixel gets the scale's color for its value: where a cold room meets
    /// a warm one, the border is a gradient through the colors in between,
    /// as on the page, and nothing fades along the outer walls.
    static func image(for scene: PlanScene) -> CGImage? {
        let cols = scene.heat.cols, rows = scene.heat.rows, n = cols * rows
        guard cols > 0, rows > 0, scene.heat.cells.count >= n else { return nil }
        // The smoothing costs more than a frame: the store makes the picture
        // off the main thread when a scene arrives, and it is kept until the
        // samples or the scale change.
        var h = Hasher()
        h.combine(cols)
        h.combine(rows)
        h.combine(scene.legend.min)
        h.combine(scene.legend.max)
        for cell in scene.heat.cells.prefix(n) {
            h.combine(cell?.v)
            h.combine(cell?.alpha)
            h.combine(cell?.room)
        }
        let key = h.finalize()
        if let cached = cache.image(for: key) { return cached }
        let outsideRooms = Set(scene.rooms.filter(\.outside).map(\.id))
        var vw = [Double](repeating: 0, count: n), aw = vw, w = vw, wo = vw
        var isOut = [Bool](repeating: false, count: n)
        for (k, cell) in scene.heat.cells.prefix(n).enumerated() {
            guard let cell else { continue }
            isOut[k] = outsideRooms.contains(cell.room)
            if isOut[k] { wo[k] = 1 } else { w[k] = 1 }
            vw[k] = cell.v
            // A faint guess (a room without a sensor) shows as the page
            // shows it.
            aw[k] = 1 - pow(1 - cell.alpha, 9)
        }
        // Inside and outside are smoothed apart: the outside reaches in only
        // through the outside walls, in the scene's values.
        let sigma = Double(cols) / 40
        func masked(_ a: [Double], _ m: [Double]) -> [Double] { zip(a, m).map { $0 * $1 } }
        let den = smooth(w, cols, rows, sigma), vs = smooth(masked(vw, w), cols, rows, sigma), avs = smooth(masked(aw, w), cols, rows, sigma)
        let deno = smooth(wo, cols, rows, sigma), vso = smooth(masked(vw, wo), cols, rows, sigma), aso = smooth(masked(aw, wo), cols, rows, sigma)
        var px = [UInt8](repeating: 0, count: n * 4)
        for k in 0..<n {
            let out = scene.heat.cells[k] != nil ? isOut[k] : deno[k] > den[k]
            let d = out ? deno[k] : den[k]
            guard d > 0.02 else { continue }
            let c = scene.legend.rgb((out ? vso[k] : vs[k]) / d), a = min((out ? aso[k] : avs[k]) / d, 1)
            // Premultiplied, as the bitmap below says.
            px[k * 4] = UInt8(c.0 * a * 255)
            px[k * 4 + 1] = UInt8(c.1 * a * 255)
            px[k * 4 + 2] = UInt8(c.2 * a * 255)
            px[k * 4 + 3] = UInt8(a * 255)
        }
        guard let provider = CGDataProvider(data: Data(px) as CFData),
              let cg = CGImage(width: cols, height: rows, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: cols * 4,
                               space: CGColorSpace(name: CGColorSpace.sRGB)!,
                               bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                               provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        else { return nil }
        cache.store(cg, for: key)
        return cg
    }

    /// A Gaussian over the grid, rows then columns, not normalized: divide
    /// by the same smoothing of the weights.
    private static func smooth(_ src: [Double], _ cols: Int, _ rows: Int, _ sigma: Double) -> [Double] {
        let r = Int((sigma * 3).rounded(.up))
        let g = (-r...r).map { exp(-Double($0 * $0) / (2 * sigma * sigma)) }
        func pass(_ a: [Double], _ horiz: Bool) -> [Double] {
            var out = [Double](repeating: 0, count: a.count)
            for y in 0..<rows {
                for x in 0..<cols {
                    var acc = 0.0
                    for i in -r...r {
                        let xx = horiz ? x + i : x, yy = horiz ? y : y + i
                        guard xx >= 0, yy >= 0, xx < cols, yy < rows else { continue }
                        acc += g[i + r] * a[yy * cols + xx]
                    }
                    out[y * cols + x] = acc
                }
            }
            return out
        }
        return pass(pass(src, true), false)
    }
}

/// The last few heat pictures, by their samples: the popover and the
/// window each draw one.
private final class HeatCache: @unchecked Sendable {
    private let lock = NSLock()
    private var items: [(Int, CGImage)] = []

    func image(for key: Int) -> CGImage? {
        lock.withLock { items.first { $0.0 == key }?.1 }
    }

    func store(_ image: CGImage, for key: Int) {
        lock.withLock {
            items.removeAll { $0.0 == key }
            items.insert((key, image), at: 0)
            if items.count > 4 { items.removeLast() }
        }
    }
}

/// An air conditioner's airflow: three dashed curves under its body, the
/// dashes running away from it. Core Animation moves the dashes, so the app
/// does no work per frame.
struct AirFlow {
    let ac: AirConditioner
    let transform: CGAffineTransform
    let scale: Double
    let moving: Bool

    /// The three curves, in the air conditioner's own units.
    static func lines() -> Path {
        var lines = Path()
        for (dx, len) in [(-9.0, 24.0), (0, 30), (9, 24)] {
            lines.move(to: CGPoint(x: dx, y: 6))
            lines.addQuadCurve(to: CGPoint(x: dx + dx * 1.4, y: 6 + len), control: CGPoint(x: dx + dx * 0.6, y: 6 + len / 2))
        }
        return lines
    }

    private func update(_ shape: CAShapeLayer) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        shape.path = Self.lines().applying(transform).cgPath
        let color = ac.cool ? Palette.cool : Palette.warm
        #if os(macOS)
        shape.strokeColor = NSColor(color).cgColor
        #else
        shape.strokeColor = UIColor(color).cgColor
        #endif
        shape.lineWidth = 2.2 * scale
        shape.lineDashPattern = [NSNumber(value: 3 * scale), NSNumber(value: 7 * scale)]
        CATransaction.commit()
        // As on the page: 20 units of dash in 1.2 s.
        let run = shape.animation(forKey: "flow") as? CABasicAnimation
        if moving, (run?.toValue as? Double) != -20 * scale {
            let flow = CABasicAnimation(keyPath: "lineDashPhase")
            flow.fromValue = 0
            flow.toValue = -20 * scale
            flow.duration = 1.2
            flow.repeatCount = .infinity
            // A phone's app comes back from the background with it running.
            flow.isRemovedOnCompletion = false
            shape.add(flow, forKey: "flow")
        } else if !moving {
            shape.removeAnimation(forKey: "flow")
        }
    }
}

#if os(macOS)
extension AirFlow: NSViewRepresentable {
    /// A view whose own layer is the shape, so it always has the view's
    /// size. Flipped, as SwiftUI's coordinates are.
    final class FlowView: NSView {
        var shape: CAShapeLayer { layer as! CAShapeLayer }
        override var isFlipped: Bool { true }
        override init(frame: NSRect) {
            super.init(frame: frame)
            wantsLayer = true
            shape.fillColor = nil
            shape.lineCap = .round
        }
        required init?(coder: NSCoder) { nil }
        override func makeBackingLayer() -> CALayer { CAShapeLayer() }
        override func hitTest(_: NSPoint) -> NSView? { nil }
    }

    func makeNSView(context _: Context) -> FlowView { FlowView() }
    func updateNSView(_ v: FlowView, context _: Context) { update(v.shape) }
}
#else
extension AirFlow: UIViewRepresentable {
    final class FlowView: UIView {
        var shape: CAShapeLayer { layer as! CAShapeLayer }
        override class var layerClass: AnyClass { CAShapeLayer.self }
        override init(frame: CGRect) {
            super.init(frame: frame)
            isUserInteractionEnabled = false
            shape.fillColor = nil
            shape.lineCap = .round
        }
        required init?(coder: NSCoder) { nil }
    }

    func makeUIView(context _: Context) -> FlowView { FlowView() }
    func updateUIView(_ v: FlowView, context _: Context) { update(v.shape) }
}
#endif
