// The plan editor's model against examples/config.json: moves, corners,
// rooms, thermometers, undo and the JSON it keeps. Run by
// macos/scripts/editor-test.sh; the app has no test target.

import Foundation
import CoreGraphics

@MainActor func run() throws {
    func check(_ c: Bool, _ m: String) { if !c { print("FAIL", m); exit(1) } else { print("ok  ", m) } }
    let ex = try PlanDoc.decode(Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))
    let m = PlanEditorModel(doc: ex)
    check(!m.dirty, "fresh model is clean")
    let living = m.room("living")!
    let a1 = m.doc.sensors["A1B2"]!
    m.moveRoom("living", from: m.doc, by: CGSize(width: 21, height: 9))
    m.endChange()
    let moved = m.room("living")!
    check(moved.points[0] == [living.points[0][0] + 20, living.points[0][1] + 10], "room moves by a snapped step: \(moved.points[0])")
    check(m.doc.sensors["A1B2"]!.x == a1.x! + 20, "its thermometer moves with it")
    check(moved.label == [living.label![0] + 20, living.label![1] + 10], "its name moves with it")
    check(m.dirty && m.canUndo, "dirty, undoable")
    m.undo()
    check(m.doc == m.saved, "undo restores")
    m.redo(); m.undo()
    m.moveCorner("living", 1, to: m.snapped(CGPoint(x: 253, y: 12), near: 5, skip: "living"))
    m.endChange()
    check(m.room("living")!.points[1] == [250, 10], "corner snaps to a neighbor's corner")
    m.addCorner("living", at: CGPoint(x: 130, y: 11))
    check(m.room("living")!.points.count == 5 && m.room("living")!.points[1] == [130, 10], "corner added on the edge: \(m.room("living")!.points)")
    check(m.pick == .corner("living", 1), "new corner is picked")
    m.deleteCorner("living", 1)
    check(m.room("living")!.points.count == 4, "corner deleted")
    m.addRoom(CGRect(x: 500, y: 20, width: 60, height: 40))
    guard case .room(let nid) = m.pick else { return check(false, "new room picked") }
    check(m.room(nid)!.name.hasPrefix("Room "), "new room \(nid)")
    m.moveSensor("C3D4", to: CGPoint(x: 520, y: 40))
    m.endChange()
    check(m.doc.sensors["C3D4"]!.room == nid, "thermometer dropped into the new room")
    m.deleteRoom(nid)
    check(m.doc.sensors["C3D4"]!.placed == false && m.doc.sensors["C3D4"]!.name == "Bedroom", "deleting a room takes its thermometer off, keeps the name")
    m.rename("ABCD", "Garage"); m.endChange()
    check(m.doc.sensors["ABCD"]?.name == "Garage", "a heard thermometer gets a name")
    m.place("ABCD")
    check(m.doc.sensors["ABCD"]!.placed, "placed")
    m.unplace("ABCD"); m.delete("ABCD")
    check(m.doc.sensors["ABCD"] == nil, "deleted")
    m.updateRoom("bedroom", kind: "outside") { $0.outside = true }
    let json = try m.doc.json()
    let back = try PlanDoc.decode(json)
    check(back.plan!.rooms.first { $0.id == "bedroom" }!.outside, "outside written")
    let empty = PlanEditorModel(doc: PlanDoc())
    empty.rename("A1B2", "Hall")
    let ej = String(decoding: try empty.doc.json(), as: UTF8.self)
    check(!ej.contains("plan") && ej.contains("Hall"), "no rooms: no plan, names kept: \(ej.replacingOccurrences(of: "\n", with: " "))")
    // Outer walls along the outside edge of the rooms: the example flat is
    // a rectangle, an L of two rooms has six corners.
    let ring = Geometry.outline(of: m.plan.rooms.map(\.cgPoints))
    check(Set(ring.map { [$0.x, $0.y] }) == Set([[10.0, 10], [410, 10], [410, 290], [10, 290]]), "outline of the flat: \(ring)")
    let l = Geometry.outline(of: [
        [CGPoint(x: 0, y: 0), CGPoint(x: 100, y: 0), CGPoint(x: 100, y: 50), CGPoint(x: 0, y: 50)],
        [CGPoint(x: 0, y: 50), CGPoint(x: 50, y: 50), CGPoint(x: 50, y: 120), CGPoint(x: 0, y: 120)],
    ])
    check(l.count == 6 && abs(Geometry.area(l)) == 100 * 50 + 50 * 70, "outline of an L: \(l)")
    m.outlineAroundRooms()
    check(m.pick == .outline && m.plan.outline.count == 4, "walls redrawn and picked")
    m.addOutlineCorner(at: CGPoint(x: 200, y: 11))
    check(m.plan.outline.count == 5 && m.pick == .outlineCorner(m.plan.outline.firstIndex(of: [200, 10])!), "wall corner added")
    if case .outlineCorner(let k) = m.pick { m.moveOutlineCorner(k, to: CGPoint(x: 200, y: 0)); m.endChange(); m.deleteOutlineCorner(k) }
    check(m.plan.outline.count == 4, "wall corner moved and deleted")
    let before = m.plan.outline
    m.moveOutline(from: before, by: CGSize(width: 9, height: 0)); m.endChange()
    check(m.plan.outline[0][0] == before[0][0] + 10, "walls moved by a snapped step")
    m.removeOutline()
    check(m.plan.outline.isEmpty && m.pick == nil, "walls removed")
    check(Geometry.gridStep([0, 0, 420, 300]) == 5 && Geometry.gridStep([0, 0, 1000, 700]) == 10, "grid steps")
    // Heard before, ignored and deleted thermometers.
    let k = PlanEditorModel(doc: PlanDoc())
    k.recorded = ["A1B2", "C3D4", "E5F6"]
    check(k.sensorIDs == ["A1B2", "C3D4", "E5F6"] && k.heard("A1B2") == nil, "offline ones stay in the list")
    k.rename("A1B2", "Neighbor")
    k.ignore("A1B2"); k.delete("C3D4")
    check(k.sensorIDs == ["E5F6"], "ignored and deleted ones leave it")
    let kj = String(decoding: try k.doc.json(), as: UTF8.self)
    check(kj.contains("ignored") && kj.contains("Neighbor") && !kj.contains("deleted"), "what the file keeps of them")
    k.undo()
    check(k.sensorIDs == ["C3D4", "E5F6"] && k.doc.deleted.isEmpty, "a deletion undone")
    k.stopIgnoring("A1B2")
    check(k.sensorIDs.count == 3 && k.doc.sensors["A1B2"]?.name == "Neighbor", "shown again, with its name")

    // The starter plan: only without a plan, and nothing to lose until changed.
    let fresh = PlanEditorModel(doc: PlanDoc())
    fresh.startIfEmpty()
    check(fresh.plan.rooms.count == 5 && fresh.plan.outline.count == 4, "starter plan with outer walls: \(fresh.plan.outline)")
    check(fresh.dirty && !fresh.unsaved && !fresh.canUndo && !fresh.shaped && !fresh.named, "untouched starter")
    fresh.setTitle(""); fresh.rename("A1B2", "")
    check(!fresh.unsaved, "an empty field entered and left is no change")
    let own = PlanEditorModel(doc: m.doc)
    own.setTitle(own.doc.title ?? ""); own.rename("B0B0", " ")
    check(!own.unsaved && !own.dirty, "nor in a plan that was kept")
    own.setTitle("Home")
    check(own.unsaved, "a new title is one")
    own.undo(); own.undo(); own.undo()
    check(!own.unsaved, "undone, there is nothing to keep")
    fresh.moveCorner("kitchen", 1, to: CGPoint(x: 950, y: 80)); fresh.endChange()
    check(fresh.unsaved && fresh.shaped && !fresh.named, "starter shaped")
    fresh.updateRoom("kitchen", kind: "name") { $0.name = "Study" }
    check(fresh.named, "starter named")
    fresh.clearPlan()
    check(fresh.plan.rooms.isEmpty && fresh.plan.outline.isEmpty, "empty sheet")
    fresh.undo()
    check(fresh.plan.rooms.count == 5, "empty sheet undone")
    let rooms = m.plan.rooms.count
    m.startIfEmpty()
    check(m.plan.rooms.count == rooms && m.starter == nil, "a plan of one's own stays")

    // The thermometer in the hand: it warms up fast, the others drift.
    func readings(_ a: Double, _ c: Double) -> [HeardSensor] {
        [("A1B2", a), ("C3D4", c)].map { HeardSensor(sensor: $0.0, name: $0.0, temperature: $0.1, humidity: 50, rssi: -60) }
    }
    let t0 = Date(timeIntervalSince1970: 1000)
    m.hear(readings(21, 20), at: t0)
    check(m.inHand == nil, "nothing in the hand at first")
    m.hear(readings(21.1, 20.2), at: t0 + 30)
    check(m.inHand == nil, "a small drift is no hand")
    m.hear(readings(21.2, 20.9), at: t0 + 60)
    check(m.inHand == "C3D4" && abs(m.rise("C3D4") - 0.9) < 0.001, "the one that warms up")
    m.hear(readings(21.2, 20.9), at: t0 + 500)
    check(m.inHand == nil, "forgotten after five minutes")
}
try MainActor.assumeIsolated { try run() }
