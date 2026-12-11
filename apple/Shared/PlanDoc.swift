import Foundation
import CoreGraphics

/// The config file the plan editor edits, as `core/src/config.rs` reads it.
/// Field names are written out, so the JSON is the same as the server's.
struct PlanDoc: Codable, Equatable {
    var title: String?
    var plan: Plan?
    var sensors: [String: SensorPlace] = [:]
    var airConditioners: [String: AcPlace] = [:]
    /// Thermometers to leave out everywhere, such as a neighbor's.
    var ignored: Set<String> = []
    /// Thermometers to delete with their history when the plan is kept.
    /// Not part of the file; here, so Undo brings them back.
    var deleted: Set<String> = []

    enum CodingKeys: String, CodingKey {
        case title, plan, sensors, ignored
        case airConditioners = "air_conditioners"
    }

    init() {}

    init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        title = try c.decodeIfPresent(String.self, forKey: .title)
        plan = try c.decodeIfPresent(Plan.self, forKey: .plan)
        sensors = try c.decodeIfPresent([String: SensorPlace].self, forKey: .sensors) ?? [:]
        airConditioners = try c.decodeIfPresent([String: AcPlace].self, forKey: .airConditioners) ?? [:]
        ignored = try c.decodeIfPresent(Set<String>.self, forKey: .ignored) ?? []
    }

    func encode(to e: Encoder) throws {
        var c = e.container(keyedBy: CodingKeys.self)
        try c.encodeIfPresent(title, forKey: .title)
        try c.encodeIfPresent(plan, forKey: .plan)
        try c.encode(sensors, forKey: .sensors)
        if !airConditioners.isEmpty { try c.encode(airConditioners, forKey: .airConditioners) }
        if !ignored.isEmpty { try c.encode(ignored.sorted(), forKey: .ignored) }
    }

    struct Plan: Codable, Equatable {
        /// x, y, width, height, as in an SVG viewBox.
        var viewBox: [Double]
        var outline: [[Double]] = []
        var rooms: [Room] = []

        enum CodingKeys: String, CodingKey {
            case viewBox = "view_box"
            case outline, rooms
        }

        init(viewBox: [Double]) { self.viewBox = viewBox }

        init(from d: Decoder) throws {
            let c = try d.container(keyedBy: CodingKeys.self)
            viewBox = try c.decode([Double].self, forKey: .viewBox)
            outline = try c.decodeIfPresent([[Double]].self, forKey: .outline) ?? []
            rooms = try c.decodeIfPresent([Room].self, forKey: .rooms) ?? []
        }

        func encode(to e: Encoder) throws {
            var c = e.container(keyedBy: CodingKeys.self)
            try c.encode(viewBox, forKey: .viewBox)
            if !outline.isEmpty { try c.encode(outline, forKey: .outline) }
            try c.encode(rooms, forKey: .rooms)
        }
    }

    struct Room: Codable, Equatable, Identifiable {
        var id: String
        var name: String
        var points: [[Double]]
        var label: [Double]?
        var labelAngle: Double?
        var small = false
        var outside = false

        enum CodingKeys: String, CodingKey {
            case id, name, points, label, small, outside
            case labelAngle = "label_angle"
        }

        init(id: String, name: String, points: [[Double]]) {
            self.id = id
            self.name = name
            self.points = points
        }

        init(from d: Decoder) throws {
            let c = try d.container(keyedBy: CodingKeys.self)
            id = try c.decode(String.self, forKey: .id)
            name = try c.decode(String.self, forKey: .name)
            points = try c.decode([[Double]].self, forKey: .points)
            label = try c.decodeIfPresent([Double].self, forKey: .label)
            labelAngle = try c.decodeIfPresent(Double.self, forKey: .labelAngle)
            small = try c.decodeIfPresent(Bool.self, forKey: .small) ?? false
            outside = try c.decodeIfPresent(Bool.self, forKey: .outside) ?? false
        }

        func encode(to e: Encoder) throws {
            var c = e.container(keyedBy: CodingKeys.self)
            try c.encode(id, forKey: .id)
            try c.encode(name, forKey: .name)
            try c.encode(points, forKey: .points)
            try c.encodeIfPresent(label, forKey: .label)
            if let labelAngle, labelAngle != 0 { try c.encode(labelAngle, forKey: .labelAngle) }
            if small { try c.encode(true, forKey: .small) }
            if outside { try c.encode(true, forKey: .outside) }
        }

        var cgPoints: [CGPoint] { points.map { CGPoint(x: $0[0], y: $0[1]) } }
        /// Where the name goes: the label, or the middle of the room.
        var labelPoint: CGPoint { label.map { CGPoint(x: $0[0], y: $0[1]) } ?? Geometry.centroid(cgPoints) }
    }

    struct SensorPlace: Codable, Equatable {
        var name: String?
        var room: String?
        var x: Double?
        var y: Double?
        var placed: Bool { x != nil && y != nil }
    }

    struct AcPlace: Codable, Equatable {
        var room: String?
        var x: Double?
        var y: Double?
        /// Which way the unit blows, in degrees; 0 is down the drawing.
        var angle: Double = 0

        init(from d: Decoder) throws {
            let c = try d.container(keyedBy: CodingKeys.self)
            room = try c.decodeIfPresent(String.self, forKey: .room)
            x = try c.decodeIfPresent(Double.self, forKey: .x)
            y = try c.decodeIfPresent(Double.self, forKey: .y)
            angle = try c.decodeIfPresent(Double.self, forKey: .angle) ?? 0
        }
    }

    /// Whether two configs say the same. A text field that was entered and
    /// left leaves an empty title or an empty entry behind, which is no
    /// change to the person.
    func same(as other: PlanDoc) -> Bool { tidy == other.tidy }

    private var tidy: PlanDoc {
        func blank(_ s: String?) -> Bool { s?.trimmingCharacters(in: .whitespaces).isEmpty ?? true }
        var d = self
        if blank(d.title) { d.title = nil }
        for (id, s) in d.sensors {
            if blank(s.name) { d.sensors[id]?.name = nil }
            if d.sensors[id] == SensorPlace() { d.sensors[id] = nil }
        }
        return d
    }

    static func decode(_ data: Data) throws -> PlanDoc {
        try JSONDecoder().decode(PlanDoc.self, from: data)
    }

    /// The JSON for the config file, with a view box that holds everything
    /// on the plan. A plan without rooms is no plan: the app then shows a
    /// square per thermometer, and the thermometers keep only their names.
    func json() throws -> Data {
        var doc = self
        if var plan = doc.plan, !plan.rooms.isEmpty {
            plan.viewBox = Geometry.fit(plan.viewBox, around: doc.contentBounds)
            doc.plan = plan
        } else {
            doc.plan = nil
            for id in doc.sensors.keys {
                doc.sensors[id]?.room = nil
                doc.sensors[id]?.x = nil
                doc.sensors[id]?.y = nil
            }
            for name in doc.airConditioners.keys {
                doc.airConditioners[name]?.room = nil
                doc.airConditioners[name]?.x = nil
                doc.airConditioners[name]?.y = nil
            }
        }
        if doc.title?.trimmingCharacters(in: .whitespaces).isEmpty == true { doc.title = nil }
        let enc = JSONEncoder()
        enc.outputFormatting = [.prettyPrinted, .sortedKeys]
        return try enc.encode(doc)
    }

    /// Everything drawn on the plan: rooms, walls, thermometers, units.
    var contentBounds: CGRect? {
        var pts: [CGPoint] = []
        for r in plan?.rooms ?? [] { pts += r.cgPoints }
        pts += (plan?.outline ?? []).map { CGPoint(x: $0[0], y: $0[1]) }
        for s in sensors.values { if let x = s.x, let y = s.y { pts.append(CGPoint(x: x, y: y)) } }
        for a in airConditioners.values { if let x = a.x, let y = a.y { pts.append(CGPoint(x: x, y: y)) } }
        guard let first = pts.first else { return nil }
        return pts.dropFirst().reduce(CGRect(origin: first, size: .zero)) { $0.union(CGRect(origin: $1, size: .zero)) }
    }

    /// The room that holds a point, the last drawn first.
    func room(at p: CGPoint) -> String? {
        plan?.rooms.last { Geometry.contains($0.cgPoints, p) }?.id
    }
}

/// Plane geometry for the editor, in plan units.
enum Geometry {
    static func contains(_ poly: [CGPoint], _ p: CGPoint) -> Bool {
        var inside = false
        var j = poly.count - 1
        for i in poly.indices {
            let a = poly[i], b = poly[j]
            if (a.y > p.y) != (b.y > p.y), p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside.toggle()
            }
            j = i
        }
        return inside
    }

    /// The center of mass of a polygon; the average of its corners when it
    /// has no area.
    static func centroid(_ poly: [CGPoint]) -> CGPoint {
        guard !poly.isEmpty else { return .zero }
        var a = 0.0, cx = 0.0, cy = 0.0
        for i in poly.indices {
            let p = poly[i], q = poly[(i + 1) % poly.count]
            let f = p.x * q.y - q.x * p.y
            a += f
            cx += (p.x + q.x) * f
            cy += (p.y + q.y) * f
        }
        if abs(a) < 1e-9 {
            let n = Double(poly.count)
            return CGPoint(x: poly.map(\.x).reduce(0, +) / n, y: poly.map(\.y).reduce(0, +) / n)
        }
        return CGPoint(x: cx / (3 * a), y: cy / (3 * a))
    }

    /// The point of segment a-b nearest to p, and how far along it is.
    static func nearest(on a: CGPoint, _ b: CGPoint, to p: CGPoint) -> CGPoint {
        let dx = b.x - a.x, dy = b.y - a.y
        let len = dx * dx + dy * dy
        guard len > 0 else { return a }
        let t = max(0, min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / len))
        return CGPoint(x: a.x + t * dx, y: a.y + t * dy)
    }

    static func distance(_ a: CGPoint, _ b: CGPoint) -> Double { hypot(a.x - b.x, a.y - b.y) }

    /// A round grid step for a drawing of this size: 1, 2 or 5 times a
    /// power of ten, about a hundredth of it.
    static func gridStep(_ viewBox: [Double]) -> Double {
        let raw = max(viewBox[2], viewBox[3]) / 100
        let p = pow(10, floor(log10(max(raw, 1e-6))))
        for m in [1.0, 2.0, 5.0] where raw <= m * p { return m * p }
        return 10 * p
    }

    /// The outside edge of polygons that touch or overlap, such as the rooms
    /// of a flat. The plane is cut into cells at every corner's x and y; a
    /// cell is filled when its middle is in some polygon, and the edges
    /// between filled and empty cells are joined into loops. Exact for
    /// rooms with straight walls along x and y; a slanted wall comes out
    /// as steps. Of several loops (rooms apart, or a courtyard), the one
    /// around the largest area.
    static func outline(of polys: [[CGPoint]]) -> [CGPoint] {
        let xs = Array(Set(polys.flatMap { $0.map(\.x) })).sorted()
        let ys = Array(Set(polys.flatMap { $0.map(\.y) })).sorted()
        guard xs.count > 1, ys.count > 1 else { return [] }
        let nx = xs.count - 1, ny = ys.count - 1
        var filled = [Bool](repeating: false, count: nx * ny)
        for i in 0..<nx {
            for j in 0..<ny {
                let c = CGPoint(x: (xs[i] + xs[i + 1]) / 2, y: (ys[j] + ys[j + 1]) / 2)
                filled[j * nx + i] = polys.contains { contains($0, c) }
            }
        }
        let on = { (i: Int, j: Int) in i >= 0 && j >= 0 && i < nx && j < ny && filled[j * nx + i] }
        // Directed edges with the filled cell on one side, as grid indices,
        // keyed by their start.
        struct P: Hashable { let i: Int, j: Int }
        var next: [P: [P]] = [:]
        for i in 0..<nx {
            for j in 0..<ny where on(i, j) {
                if !on(i, j - 1) { next[P(i: i, j: j), default: []].append(P(i: i + 1, j: j)) }
                if !on(i + 1, j) { next[P(i: i + 1, j: j), default: []].append(P(i: i + 1, j: j + 1)) }
                if !on(i, j + 1) { next[P(i: i + 1, j: j + 1), default: []].append(P(i: i, j: j + 1)) }
                if !on(i - 1, j) { next[P(i: i, j: j + 1), default: []].append(P(i: i, j: j)) }
            }
        }
        var loops: [[CGPoint]] = []
        while let start = next.keys.first(where: { !(next[$0] ?? []).isEmpty }) {
            var loop: [P] = [start]
            var at = start
            while let to = next[at]?.popLast() {
                if to == start { break }
                loop.append(to)
                at = to
            }
            loops.append(simplify(loop.map { CGPoint(x: xs[$0.i], y: ys[$0.j]) }))
        }
        return loops.max { abs(area($0)) < abs(area($1)) } ?? []
    }

    /// A loop without the corners that lie on a straight line.
    private static func simplify(_ pts: [CGPoint]) -> [CGPoint] {
        guard pts.count > 3 else { return pts }
        return pts.indices.compactMap { k in
            let a = pts[(k + pts.count - 1) % pts.count], b = pts[k], c = pts[(k + 1) % pts.count]
            let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)
            return abs(cross) < 1e-9 ? nil : b
        }
    }

    static func area(_ pts: [CGPoint]) -> Double {
        pts.indices.reduce(0) { s, k in
            let p = pts[k], q = pts[(k + 1) % pts.count]
            return s + p.x * q.y - q.x * p.y
        } / 2
    }

    /// The view box, grown with a margin when `bounds` reach out of it.
    static func fit(_ viewBox: [Double], around bounds: CGRect?) -> [Double] {
        let box = CGRect(x: viewBox[0], y: viewBox[1], width: viewBox[2], height: viewBox[3])
        guard let b = bounds, !box.contains(b) else { return viewBox }
        let m = max(b.width, b.height) * 0.03 + 4
        let r = box.union(b.insetBy(dx: -m, dy: -m))
        return [Double(r.minX), Double(r.minY), Double(r.width), Double(r.height)].map(round1)
    }

    /// The view box that frames `bounds` with a margin, for "Fit".
    static func frame(_ bounds: CGRect) -> [Double] {
        let m = max(b(bounds).width, b(bounds).height) * 0.05 + 4
        let r = b(bounds).insetBy(dx: -m, dy: -m)
        return [Double(r.minX), Double(r.minY), Double(r.width), Double(r.height)].map(round1)
    }

    private static func b(_ r: CGRect) -> CGRect {
        CGRect(x: r.minX, y: r.minY, width: max(r.width, 50), height: max(r.height, 50))
    }
}
