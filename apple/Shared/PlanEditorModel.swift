import Foundation
import Observation
import SwiftUI

/// What the person picked in the plan editor.
enum EditorPick: Equatable {
    case room(String)
    case corner(String, Int)
    case sensor(String)
    /// The outer walls, or one corner of them.
    case outline
    case outlineCorner(Int)
}

/// A thermometer the app hears now, from the service's /api/discover.
struct HeardSensor: Decodable, Identifiable {
    let sensor: String
    let name: String
    let temperature: Double
    let humidity: Double
    let rssi: Int?
    var id: String { sensor }
}

/// The plan editor's state: the config being edited, what is picked, the
/// undo history and the picture to trace.
@MainActor
@Observable
final class PlanEditorModel {
    private(set) var doc: PlanDoc
    var pick: EditorPick?
    /// Draw a room by dragging a rectangle, instead of picking and moving.
    var drawing = false
    var snap = true
    /// Option is held: corners go exactly where the pointer is, off the
    /// grid and off other corners.
    var free = false
    private(set) var heard: [HeardSensor] = []
    /// Every thermometer with a recorded history, heard now or not.
    var recorded: Set<String> = []
    /// The temperatures of the last minutes, to see which one is warming up.
    private var warming: [String: [(at: Date, t: Double)]] = [:]
    /// The last saved or loaded config, to tell whether there are changes.
    private(set) var saved: PlanDoc

    private var past: [PlanDoc] = []
    private var future: [PlanDoc] = []
    /// The kind of the last change, so typing a name is one undo step.
    private var lastKind: String?
    private var lastAt = Date.distantPast

    /// The picture under the plan, kept in the app's folder, and where it
    /// lies in plan units.
    var picture: PlatformImage?
    var pictureRect: CGRect = .zero { didSet { savePictureRect() } }
    var pictureOpacity: Double = UserDefaults.standard.object(forKey: "tracePictureOpacity") as? Double ?? 0.5 {
        didSet { UserDefaults.standard.set(pictureOpacity, forKey: "tracePictureOpacity") }
    }

    static var pictureFile: URL { Store.dataFolder.appendingPathComponent("trace-picture") }

    init(doc: PlanDoc) {
        var d = doc
        Self.prepare(&d)
        self.doc = d
        self.saved = d
        loadPicture()
    }

    /// A config as the editor needs it: with a plan to draw on. The app
    /// alone has no air conditioners, so the editor shows none, but a
    /// server's config keeps its own, and they move with their rooms.
    private static func prepare(_ d: inout PlanDoc) {
        if d.plan == nil { d.plan = PlanDoc.Plan(viewBox: [0, 0, 1000, 700]) }
    }

    var dirty: Bool { !doc.same(as: saved) }
    var canUndo: Bool { !past.isEmpty }
    var canRedo: Bool { !future.isEmpty }
    var plan: PlanDoc.Plan { doc.plan ?? PlanDoc.Plan(viewBox: [0, 0, 1000, 700]) }
    var viewBox: [Double] { plan.viewBox }
    var gridStep: Double { Geometry.gridStep(viewBox) }

    /// Changes the config as one undo step. Changes of the same `kind` in
    /// quick succession (typing a name, a drag) make one step.
    func change(_ kind: String? = nil, _ body: (inout PlanDoc) -> Void) {
        var next = doc
        body(&next)
        guard next != doc else { return }
        let now = Date()
        if kind == nil || kind != lastKind || now.timeIntervalSince(lastAt) > 1.5 {
            past.append(doc)
            if past.count > 200 { past.removeFirst() }
        }
        future = []
        lastKind = kind
        lastAt = now
        doc = next
    }

    /// Ends a run of changes of one kind, such as a drag.
    func endChange() { lastKind = nil }

    func undo() {
        guard let prev = past.popLast() else { return }
        future.append(doc)
        doc = prev
        lastKind = nil
        dropStalePick()
    }

    func redo() {
        guard let next = future.popLast() else { return }
        past.append(doc)
        doc = next
        lastKind = nil
        dropStalePick()
    }

    /// Starts over from another config, as one undo step.
    func load(_ d: PlanDoc, asSaved: Bool = false) {
        var d = d
        Self.prepare(&d)
        past.append(doc)
        future = []
        doc = d
        if asSaved { saved = d }
        pick = nil
        lastKind = nil
    }

    func markSaved() {
        doc.deleted = []
        saved = doc
        starter = nil
    }

    // MARK: The first plan

    /// The plan a person without one starts from, while they change it.
    private(set) var starter: PlanDoc?

    /// Whether closing the editor would lose work.
    var unsaved: Bool { dirty && !(starter.map(doc.same) ?? false) }

    /// A simple flat to change into one's own, if there is no plan yet:
    /// easier than an empty sheet, and it shows what a plan is.
    func startIfEmpty() {
        guard plan.rooms.isEmpty else { return }
        func room(_ id: String, _ name: String, _ x: Double, _ y: Double, _ w: Double, _ h: Double) -> PlanDoc.Room {
            PlanDoc.Room(id: id, name: name, points: [[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
        }
        var p = PlanDoc.Plan(viewBox: [0, 0, 1000, 700])
        p.rooms = [
            room("living-room", "Living room", 100, 80, 460, 320),
            room("kitchen", "Kitchen", 560, 80, 340, 220),
            room("hallway", "Hallway", 560, 300, 340, 100),
            room("bedroom", "Bedroom", 100, 400, 460, 220),
            room("bathroom", "Bathroom", 560, 400, 340, 220),
        ]
        p.outline = Geometry.outline(of: p.rooms.map(\.cgPoints)).map { [$0.x, $0.y] }
        doc.plan = p
        starter = doc
        past = []
        future = []
    }

    /// An empty sheet instead, as one undo step.
    func clearPlan() {
        change { d in
            d.plan?.rooms = []
            d.plan?.outline = []
            for k in d.sensors.keys {
                d.sensors[k]?.room = nil
                d.sensors[k]?.x = nil
                d.sensors[k]?.y = nil
            }
        }
        endChange()
        pick = nil
    }

    /// What the person has done of the guide's steps.
    var shaped: Bool { starter.map { $0.plan?.rooms.map(\.points) != plan.rooms.map(\.points) } ?? false }
    var named: Bool {
        guard let before = starter?.plan?.rooms.map(\.name) else { return false }
        return plan.rooms.contains { !before.contains($0.name) && !$0.name.hasPrefix("Room ") }
    }
    var placedAny: Bool { doc.sensors.values.contains(where: \.placed) }

    private func dropStalePick() {
        switch pick {
        case .room(let id), .corner(let id, _):
            if roomIndex(id) == nil { pick = nil }
        case .sensor(let id):
            if doc.sensors[id]?.placed != true { pick = nil }
        case .outline, .outlineCorner:
            if plan.outline.count < 3 { pick = nil }
        case nil:
            break
        }
    }

    func roomIndex(_ id: String) -> Int? { doc.plan?.rooms.firstIndex { $0.id == id } }

    func room(_ id: String) -> PlanDoc.Room? { roomIndex(id).map { doc.plan!.rooms[$0] } }

    var pickedRoomID: String? {
        switch pick {
        case .room(let id), .corner(let id, _): id
        default: nil
        }
    }

    /// A point on the grid, or on a corner of another room near it.
    func snapped(_ p: CGPoint, near pixels: Double, skip room: String? = nil) -> CGPoint {
        guard snap, !free else { return p }
        var best: CGPoint?
        var bestD = pixels
        for r in plan.rooms where r.id != room {
            for c in r.cgPoints {
                let d = Geometry.distance(c, p)
                if d < bestD { bestD = d; best = c }
            }
        }
        if let best { return best }
        let s = gridStep
        return CGPoint(x: (p.x / s).rounded() * s, y: (p.y / s).rounded() * s)
    }

    // MARK: Rooms

    /// A new room, with an ID and a name no other room has.
    func addRoom(_ rect: CGRect) {
        var n = (doc.plan?.rooms.count ?? 0) + 1
        while roomIndex("room-\(n)") != nil { n += 1 }
        let id = "room-\(n)"
        let pts = [[rect.minX, rect.minY], [rect.maxX, rect.minY], [rect.maxX, rect.maxY], [rect.minX, rect.maxY]]
            .map { $0.map { round1(Double($0)) } }
        change { d in
            if d.plan == nil { d.plan = PlanDoc.Plan(viewBox: [0, 0, 1000, 700]) }
            d.plan!.rooms.append(PlanDoc.Room(id: id, name: "Room \(n)", points: pts))
        }
        endChange()
        pick = .room(id)
    }

    /// A room in the middle of the drawing, a fifth of its size.
    func addRoomInMiddle() {
        let vb = viewBox, s = gridStep
        let w = (vb[2] / 5 / s).rounded() * s, h = (vb[3] / 5 / s).rounded() * s
        let x = ((vb[0] + (vb[2] - w) / 2) / s).rounded() * s, y = ((vb[1] + (vb[3] - h) / 2) / s).rounded() * s
        addRoom(CGRect(x: x, y: y, width: max(w, s), height: max(h, s)))
    }

    func deleteRoom(_ id: String) {
        change { d in
            d.plan?.rooms.removeAll { $0.id == id }
            for (k, s) in d.sensors where s.room == id {
                d.sensors[k]?.room = nil
                d.sensors[k]?.x = nil
                d.sensors[k]?.y = nil
            }
            for (k, a) in d.airConditioners where a.room == id {
                d.airConditioners[k]?.room = nil
            }
        }
        endChange()
        pick = nil
    }

    /// Moves a room with its name, thermometers and units by `delta`, from
    /// the room as it was when the drag began.
    func moveRoom(_ id: String, from start: PlanDoc, by delta: CGSize) {
        guard let i = start.plan?.rooms.firstIndex(where: { $0.id == id }) else { return }
        let r = start.plan!.rooms[i]
        let pts = r.points.map { [round1($0[0] + delta.width), round1($0[1] + delta.height)] }
        // Snap by the first corner, so the room keeps its shape.
        let first = CGPoint(x: pts[0][0], y: pts[0][1])
        let s = snapped(first, near: 0, skip: id)
        let dx = s.x - first.x, dy = s.y - first.y
        let shift = { (x: Double, y: Double) in [round1(x + dx), round1(y + dy)] }
        change("move-\(id)") { d in
            d.plan!.rooms[i].points = pts.map { shift($0[0], $0[1]) }
            if let l = r.label { d.plan!.rooms[i].label = shift(l[0] + delta.width, l[1] + delta.height) }
            for (k, s) in start.sensors where s.room == id {
                if let x = s.x, let y = s.y {
                    let p = shift(x + delta.width, y + delta.height)
                    d.sensors[k]?.x = p[0]
                    d.sensors[k]?.y = p[1]
                }
            }
            for (k, a) in start.airConditioners where a.room == id {
                if let x = a.x, let y = a.y {
                    let p = shift(x + delta.width, y + delta.height)
                    d.airConditioners[k]?.x = p[0]
                    d.airConditioners[k]?.y = p[1]
                }
            }
        }
    }

    func moveCorner(_ id: String, _ k: Int, to p: CGPoint) {
        guard let i = roomIndex(id) else { return }
        change("corner-\(id)-\(k)") { d in d.plan!.rooms[i].points[k] = [round1(p.x), round1(p.y)] }
    }

    func moveLabel(_ id: String, to p: CGPoint) {
        guard let i = roomIndex(id) else { return }
        change("label-\(id)") { d in d.plan!.rooms[i].label = [round1(p.x), round1(p.y)] }
    }

    /// Adds a corner on the edge of a room nearest to `p`.
    func addCorner(_ id: String, at p: CGPoint) {
        guard let i = roomIndex(id) else { return }
        let pts = doc.plan!.rooms[i].cgPoints
        var best = 0, bestD = Double.infinity, at = p
        for k in pts.indices {
            let q = Geometry.nearest(on: pts[k], pts[(k + 1) % pts.count], to: p)
            let d = Geometry.distance(q, p)
            if d < bestD { bestD = d; best = k; at = q }
        }
        let s = snapped(at, near: 0, skip: id)
        change { d in d.plan!.rooms[i].points.insert([round1(s.x), round1(s.y)], at: best + 1) }
        endChange()
        pick = .corner(id, best + 1)
    }

    func deleteCorner(_ id: String, _ k: Int) {
        guard let i = roomIndex(id), doc.plan!.rooms[i].points.count > 3 else { return }
        change { d in d.plan!.rooms[i].points.remove(at: k) }
        endChange()
        pick = .room(id)
    }

    func updateRoom(_ id: String, kind: String, _ body: (inout PlanDoc.Room) -> Void) {
        guard let i = roomIndex(id) else { return }
        change("\(kind)-\(id)") { d in body(&d.plan!.rooms[i]) }
    }

    // MARK: Thermometers and units

    /// Every thermometer to show in the list: the ones in the config, the
    /// ones heard now and the ones heard before.
    var sensorIDs: [String] {
        Set(doc.sensors.keys).union(heard.map(\.sensor)).union(recorded)
            .subtracting(doc.ignored).subtracting(doc.deleted).sorted()
    }

    /// Leaves a thermometer out of the app: off the plan, not recorded. Its
    /// name stays for the list of the ignored ones.
    func ignore(_ id: String) {
        change { d in
            d.sensors[id]?.x = nil
            d.sensors[id]?.y = nil
            d.sensors[id]?.room = nil
            d.ignored.insert(id)
        }
        endChange()
        if pick == .sensor(id) { pick = nil }
    }

    func stopIgnoring(_ id: String) {
        change { d in d.ignored.remove(id) }
        endChange()
    }

    func hear(_ sensors: [HeardSensor], at now: Date = .now) {
        heard = sensors
        for s in sensors {
            let recent = (warming[s.sensor] ?? []).filter { now.timeIntervalSince($0.at) < 300 }
            warming[s.sensor] = recent + [(now, s.temperature)]
        }
    }

    /// How much a thermometer has warmed up in the last five minutes.
    func rise(_ id: String) -> Double {
        guard let h = heard(id), let low = warming[id]?.map(\.t).min() else { return 0 }
        return h.temperature - low
    }

    /// The thermometer someone is holding: the one that warms up most, and
    /// faster than a room does. The server's page finds it the same way.
    var inHand: String? {
        heard.map(\.sensor).filter { rise($0) >= 0.35 }.max { rise($0) < rise($1) }
    }

    func heard(_ id: String) -> HeardSensor? { heard.first { $0.sensor == id } }

    func moveSensor(_ id: String, to p: CGPoint) {
        change("sensor-\(id)") { d in
            var s = d.sensors[id] ?? PlanDoc.SensorPlace()
            s.x = round1(p.x)
            s.y = round1(p.y)
            s.room = d.room(at: p)
            d.sensors[id] = s
        }
    }

    /// Puts a thermometer on the plan: in the middle of the picked room, or
    /// of the drawing.
    func place(_ id: String) {
        let p: CGPoint
        if let rid = pickedRoomID, let r = room(rid) {
            p = Geometry.centroid(r.cgPoints)
        } else {
            let vb = viewBox
            p = CGPoint(x: vb[0] + vb[2] / 2, y: vb[1] + vb[3] / 2)
        }
        moveSensor(id, to: p)
        endChange()
        pick = .sensor(id)
    }

    func unplace(_ id: String) {
        change { d in
            d.sensors[id]?.x = nil
            d.sensors[id]?.y = nil
            d.sensors[id]?.room = nil
        }
        endChange()
        if pick == .sensor(id) { pick = nil }
    }

    /// Deletes a thermometer: no name, no place, and no history once the
    /// plan is kept.
    func delete(_ id: String) {
        change { d in
            d.sensors[id] = nil
            d.deleted.insert(id)
        }
        endChange()
        if pick == .sensor(id) { pick = nil }
    }

    func rename(_ id: String, _ name: String) {
        change("name-\(id)") { d in
            var s = d.sensors[id] ?? PlanDoc.SensorPlace()
            s.name = name.trimmingCharacters(in: .whitespaces).isEmpty ? nil : name
            d.sensors[id] = s
        }
    }

    // MARK: Drawing area

    func setTitle(_ t: String) { change("title") { $0.title = t } }

    /// Frames the drawing around what is on it.
    func fitToContent() {
        guard let b = doc.contentBounds else { return }
        change { d in d.plan?.viewBox = Geometry.frame(b) }
        endChange()
    }

    func removeOutline() {
        change { d in d.plan?.outline = [] }
        endChange()
        pick = nil
    }

    var outlinePicked: Bool {
        switch pick {
        case .outline, .outlineCorner: true
        default: false
        }
    }

    /// The outer walls along the outside edge of all rooms. Rooms that
    /// touch make one outline; for rooms apart, the walls go around the
    /// largest group.
    func outlineAroundRooms() {
        let outline = Geometry.outline(of: plan.rooms.map(\.cgPoints))
        guard outline.count > 2 else { return }
        change { d in d.plan?.outline = outline.map { [round1($0.x), round1($0.y)] } }
        endChange()
        pick = .outline
    }

    func moveOutlineCorner(_ k: Int, to p: CGPoint) {
        guard plan.outline.indices.contains(k) else { return }
        change("outline-corner-\(k)") { d in d.plan!.outline[k] = [round1(p.x), round1(p.y)] }
    }

    /// Moves the outer walls by `delta` from where they were when the drag
    /// began, snapped by their first corner.
    func moveOutline(from start: [[Double]], by delta: CGSize) {
        guard let f = start.first else { return }
        let first = CGPoint(x: f[0] + delta.width, y: f[1] + delta.height)
        let s = snapped(first, near: 0)
        let dx = s.x - f[0], dy = s.y - f[1]
        change("outline-move") { d in d.plan!.outline = start.map { [round1($0[0] + dx), round1($0[1] + dy)] } }
    }

    func addOutlineCorner(at p: CGPoint) {
        let pts = plan.outline.map { CGPoint(x: $0[0], y: $0[1]) }
        guard pts.count > 2 else { return }
        var best = 0, bestD = Double.infinity, at = p
        for k in pts.indices {
            let q = Geometry.nearest(on: pts[k], pts[(k + 1) % pts.count], to: p)
            let dd = Geometry.distance(q, p)
            if dd < bestD { bestD = dd; best = k; at = q }
        }
        let s = snapped(at, near: 0)
        change { d in d.plan!.outline.insert([round1(s.x), round1(s.y)], at: best + 1) }
        endChange()
        pick = .outlineCorner(best + 1)
    }

    func deleteOutlineCorner(_ k: Int) {
        guard plan.outline.count > 3, plan.outline.indices.contains(k) else { return }
        change { d in d.plan!.outline.remove(at: k) }
        endChange()
        pick = .outline
    }

    // MARK: Picture

    func setPicture(_ data: Data) throws {
        guard let img = PlatformImage(data: data) else { throw CocoaError(.fileReadCorruptFile) }
        try data.write(to: Self.pictureFile, options: .atomic)
        picture = img
        // The picture fills the drawing, keeping its proportions.
        let vb = viewBox
        let k = min(vb[2] / img.size.width, vb[3] / img.size.height)
        let w = img.size.width * k, h = img.size.height * k
        pictureRect = CGRect(x: vb[0] + (vb[2] - w) / 2, y: vb[1] + (vb[3] - h) / 2, width: w, height: h)
    }

    func removePicture() {
        try? FileManager.default.removeItem(at: Self.pictureFile)
        picture = nil
        UserDefaults.standard.removeObject(forKey: "tracePictureRect")
    }

    /// Scales the picture about its center.
    func scalePicture(_ factor: Double) {
        let r = pictureRect, c = CGPoint(x: r.midX, y: r.midY)
        let w = r.width * factor, h = r.height * factor
        pictureRect = CGRect(x: c.x - w / 2, y: c.y - h / 2, width: w, height: h)
    }

    private func loadPicture() {
        guard let img = (try? Data(contentsOf: Self.pictureFile)).flatMap(PlatformImage.init(data:)),
              let a = UserDefaults.standard.array(forKey: "tracePictureRect") as? [Double], a.count == 4 else { return }
        picture = img
        pictureRect = CGRect(x: a[0], y: a[1], width: a[2], height: a[3])
    }

    private func savePictureRect() {
        guard picture != nil else { return }
        let r = pictureRect
        UserDefaults.standard.set([r.minX, r.minY, r.width, r.height], forKey: "tracePictureRect")
    }
}

/// A coordinate rounded to a tenth, as the config keeps it.
func round1(_ v: Double) -> Double { (v * 10).rounded() / 10 }
