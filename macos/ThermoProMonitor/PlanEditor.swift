import SwiftUI
import UniformTypeIdentifiers

/// The floor plan editor: rooms drawn over an optional picture of the
/// plan, the thermometers placed in them, and the names. "Use This Plan"
/// keeps the result as this app's config file, the same JSON the server
/// reads.
struct PlanEditorWindow: View {
    static let id = "plan-editor"
    @Environment(Store.self) private var store
    @Environment(\.dismissWindow) private var dismissWindow
    @State private var model = PlanEditorModel(doc: PlanEditorWindow.current())
    @State private var message: String?

    /// The config this app uses now, or an empty one. For screenshots,
    /// `-snapshotConfig <base64 of a config>` gives one instead (plain
    /// JSON in an argument would be read as a property list).
    static func current() -> PlanDoc {
        if UserDefaults.standard.string(forKey: "snapshot") != nil,
           let b64 = UserDefaults.standard.string(forKey: "snapshotConfig"),
           let data = Data(base64Encoded: b64, options: .ignoreUnknownCharacters),
           let d = try? PlanDoc.decode(data) {
            return d
        }
        return (try? Data(contentsOf: Store.configFile)).flatMap { try? PlanDoc.decode($0) } ?? PlanDoc()
    }

    var body: some View {
        HSplitView {
            VStack(spacing: 0) {
                if let message {
                    HStack {
                        Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                        Text(message).font(.callout)
                        Spacer()
                        Button("Dismiss") { self.message = nil }.buttonStyle(.borderless)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(.orange.opacity(0.12))
                }
                PlanCanvas(model: model)
                    .frame(minWidth: 560, minHeight: 480)
                hint
            }
            EditorInspector(model: model)
                .frame(minWidth: 300, idealWidth: 330, maxWidth: 420)
        }
        .navigationTitle("Floor Plan")
        .navigationSubtitle(model.dirty ? "Edited" : "")
        .toolbar { toolbar }
        .task { await listen() }
        .onAppear {
            model.load(Self.current(), asSaved: true)
            if Screenshots.kind == "editor", let first = model.plan.rooms.first { model.pick = .room(first.id) }
        }
    }

    private var hint: some View {
        Text(model.drawing
             ? "Drag a rectangle to add a room. Press Escape to stop."
             : "Drag rooms, corners, names and thermometers; hold Option to place them exactly, off the grid. Double-click a wall to add a corner, a corner to delete it. Drag an empty spot to move the picture.")
            .font(.caption)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(.bar)
    }

    @ToolbarContentBuilder private var toolbar: some ToolbarContent {
        ToolbarItemGroup(placement: .navigation) {
            Button { model.undo() } label: { Label("Undo", systemImage: "arrow.uturn.backward").labelStyle(.titleAndIcon) }
                .keyboardShortcut("z", modifiers: .command)
                .disabled(!model.canUndo)
                .help("Undo (Command-Z)")
            Button { model.redo() } label: { Label("Redo", systemImage: "arrow.uturn.forward").labelStyle(.titleAndIcon) }
                .keyboardShortcut("z", modifiers: [.command, .shift])
                .disabled(!model.canRedo)
                .help("Redo (Shift-Command-Z)")
        }
        ToolbarItemGroup(placement: .principal) {
            Toggle(isOn: Bindable(model).drawing) {
                Label("Draw Room", systemImage: "plus.square.dashed").labelStyle(.titleAndIcon)
            }
            .help("Drag a rectangle on the plan to add a room")
            Toggle(isOn: Bindable(model).snap) {
                Label("Snap to Grid", systemImage: "squareshape.split.3x3").labelStyle(.titleAndIcon)
            }
            .help("Keep corners on the grid and on the corners of other rooms")
            Button { tracePicture() } label: { Label("Trace Picture…", systemImage: "photo").labelStyle(.titleAndIcon) }
                .help("Put a picture of the floor plan under the rooms, to draw over it")
        }
        ToolbarItemGroup(placement: .primaryAction) {
            Menu {
                Button("Open Config…") { openConfig() }
                Button("Paste Config") { pasteConfig() }
                Divider()
                Button("Copy Config") { copyConfig() }
            } label: {
                Label("Config", systemImage: "doc.text").labelStyle(.titleAndIcon)
            }
            .help("Start from a config.json, or copy this one for a server")
            Button("Use This Plan") { keep() }
                .keyboardShortcut("s", modifiers: .command)
                .buttonStyle(.borderedProminent)
                .help("Keep the plan and the names as this app's config (Command-S)")
        }
    }

    /// The thermometers heard now, for the list, every few seconds.
    private func listen() async {
        struct Answer: Decodable { let sensors: [HeardSensor] }
        while !Task.isCancelled {
            if let data = await store.answer("/api/discover"), let a = try? JSONDecoder().decode(Answer.self, from: data) {
                model.heard = a.sensors
            }
            try? await Task.sleep(for: .seconds(3))
        }
    }

    private func keep() {
        do {
            let data = try model.doc.json()
            try checkConfig(json: String(decoding: data, as: UTF8.self))
            if try store.useConfig(data) {
                model.markSaved()
                message = nil
                dismissWindow(id: Self.id)
            }
        } catch {
            message = "The plan was not kept: \(error)"
        }
    }

    private func openConfig() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.json]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            model.load(try PlanDoc.decode(Data(contentsOf: url)))
            message = nil
        } catch {
            message = "\(url.lastPathComponent) is not a config: \(error.localizedDescription)"
        }
    }

    private func pasteConfig() {
        guard let text = NSPasteboard.general.string(forType: .string) else {
            message = "The clipboard has no text."
            return
        }
        do {
            model.load(try PlanDoc.decode(Data(text.utf8)))
            message = nil
        } catch {
            message = "The clipboard has no config."
        }
    }

    private func copyConfig() {
        guard let data = try? model.doc.json() else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(String(decoding: data, as: UTF8.self), forType: .string)
    }

    private func tracePicture() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        panel.message = "Choose a picture of the floor plan to draw the rooms over."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            try model.setPicture(Data(contentsOf: url))
        } catch {
            message = "Could not open \(url.lastPathComponent) as a picture."
        }
    }
}

// MARK: - Canvas

/// Plan units to points on the screen: the drawing fit into the view.
struct PlanTransform {
    let viewBox: [Double]
    let size: CGSize
    var margin: Double = 24

    var scale: Double {
        min((size.width - 2 * margin) / max(viewBox[2], 1), (size.height - 2 * margin) / max(viewBox[3], 1))
    }
    private var offset: CGPoint {
        CGPoint(x: (size.width - viewBox[2] * scale) / 2, y: (size.height - viewBox[3] * scale) / 2)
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
struct PlanCanvas: View {
    let model: PlanEditorModel
    @State private var drag: Drag?
    @FocusState private var focused: Bool

    private enum Drag {
        case room(String, start: PlanDoc, from: CGPoint)
        case corner(String, Int)
        case label(String, offset: CGSize)
        case sensor(String)
        case ac(String)
        case outline(start: [[Double]], from: CGPoint)
        case outlineCorner(Int)
        case picture(start: CGRect, from: CGPoint)
        case draw(from: CGPoint, to: CGPoint)
        case nothing
    }

    var body: some View {
        GeometryReader { geo in
            let t = PlanTransform(viewBox: model.viewBox, size: geo.size)
            Canvas { ctx, _ in draw(&ctx, t) }
                .contentShape(Rectangle())
                .gesture(dragGesture(t))
                .simultaneousGesture(SpatialTapGesture(count: 2).onEnded { v in doubleClick(t.plan(v.location), t) })
        }
        .background(Color(nsColor: .textBackgroundColor))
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
            c.draw(Image(nsImage: pic), in: t.view(model.pictureRect))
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
        #if !STANDALONE
        for (name, a) in model.doc.airConditioners.sorted(by: { $0.key < $1.key }) {
            guard let x = a.x, let y = a.y else { continue }
            var c = ctx
            let v = t.view(CGPoint(x: x, y: y))
            c.translateBy(x: v.x, y: v.y)
            c.rotate(by: .degrees(a.angle))
            let body = Path(roundedRect: CGRect(x: -13, y: -5, width: 26, height: 10), cornerRadius: 3)
            c.fill(body, with: .color(model.pick == .ac(name) ? accent : .gray))
            var arrow = Path()
            arrow.move(to: CGPoint(x: -5, y: 8))
            arrow.addLine(to: CGPoint(x: 0, y: 15))
            arrow.addLine(to: CGPoint(x: 5, y: 8))
            c.stroke(arrow, with: .color(.gray), lineWidth: 1.5)
            ctx.draw(Text(name).font(.caption2).foregroundStyle(.secondary), at: CGPoint(x: v.x, y: v.y - 14))
        }
        #endif
        // Thermometers on top.
        for (id, s) in model.doc.sensors.sorted(by: { $0.key < $1.key }) {
            guard let x = s.x, let y = s.y else { continue }
            let v = t.view(CGPoint(x: x, y: y))
            let picked = model.pick == .sensor(id)
            let dot = Path(ellipseIn: CGRect(x: v.x - 8, y: v.y - 8, width: 16, height: 16))
            ctx.fill(dot, with: .color(picked ? accent : Color(red: 0.95, green: 0.45, blue: 0.2)))
            ctx.stroke(dot, with: .color(.white), lineWidth: 2)
            var text = s.name ?? id
            if let h = model.heard(id) { text += String(format: "  %.1f°", h.temperature) }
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

    /// What is under a point on the screen, the topmost first.
    private func hit(_ v: CGPoint, _ t: PlanTransform) -> Drag {
        let p = t.plan(v)
        let outline = model.plan.outline.map { CGPoint(x: $0[0], y: $0[1]) }
        if model.outlinePicked {
            for (k, c) in outline.enumerated() where Geometry.distance(t.view(c), v) < 8 {
                return .outlineCorner(k)
            }
        }
        if let id = model.pickedRoomID, let r = model.room(id) {
            for (k, c) in r.cgPoints.enumerated() where Geometry.distance(t.view(c), v) < 8 {
                return .corner(id, k)
            }
        }
        for (id, s) in model.doc.sensors {
            if let x = s.x, let y = s.y, Geometry.distance(t.view(CGPoint(x: x, y: y)), v) < 11 { return .sensor(id) }
        }
        #if !STANDALONE
        for (name, a) in model.doc.airConditioners {
            if let x = a.x, let y = a.y, Geometry.distance(t.view(CGPoint(x: x, y: y)), v) < 14 { return .ac(name) }
        }
        #endif
        for r in model.plan.rooms.reversed() {
            let l = t.view(r.labelPoint)
            let w = Double(r.name.count) * 4 + 8
            if abs(v.x - l.x) < w, abs(v.y - l.y) < 9 {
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
                model.free = NSEvent.modifierFlags.contains(.option)
                if drag == nil {
                    let start = t.plan(g.startLocation)
                    if model.drawing {
                        let s = model.snapped(start, near: 8 / t.scale)
                        drag = .draw(from: s, to: s)
                    } else {
                        drag = hit(g.startLocation, t)
                        pickFromDrag()
                    }
                }
                // A click without a move only picks.
                guard hypot(g.translation.width, g.translation.height) > 2 else { return }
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
                case .ac(let name):
                    model.moveAc(name, to: p)
                case .outline(let start, let from):
                    model.moveOutline(from: start, by: CGSize(width: p.x - from.x, height: p.y - from.y))
                case .outlineCorner(let k):
                    model.moveOutlineCorner(k, to: model.snapped(p, near: near))
                case .picture(let r, let from):
                    model.pictureRect = r.offsetBy(dx: p.x - from.x, dy: p.y - from.y)
                case .draw(let a, _):
                    drag = .draw(from: a, to: model.snapped(p, near: near))
                case .nothing, nil:
                    break
                }
            }
            .onEnded { g in
                let moved = hypot(g.translation.width, g.translation.height) > 2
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
        case .ac(let name): model.pick = .ac(name)
        case .outline: model.pick = .outline
        case .outlineCorner(let k): model.pick = .outlineCorner(k)
        default: break
        }
    }

    /// Whether a point is on a wall of a polygon, within a few points on
    /// the screen.
    private func nearEdge(_ pts: [CGPoint], _ p: CGPoint, _ t: PlanTransform) -> Bool {
        guard pts.count > 2 else { return false }
        return pts.indices.contains { k in
            Geometry.distance(t.view(Geometry.nearest(on: pts[k], pts[(k + 1) % pts.count], to: p)), t.view(p)) < 6
        }
    }

    /// A double click on a wall of the outer walls or of a room adds a
    /// corner there.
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
        if model.outlinePicked, nearEdge(outline, p, t) {
            model.addOutlineCorner(at: p)
            return
        }
        let rooms = [model.pickedRoomID].compactMap { $0 } + model.plan.rooms.reversed().map(\.id)
        for id in rooms {
            guard let r = model.room(id) else { continue }
            let pts = r.cgPoints
            let onEdge = pts.indices.contains { k in
                Geometry.distance(t.view(Geometry.nearest(on: pts[k], pts[(k + 1) % pts.count], to: p)), t.view(p)) < 8
            }
            if onEdge {
                model.addCorner(id, at: p)
                return
            }
        }
        if nearEdge(outline, p, t) { model.addOutlineCorner(at: p) }
    }

    private func deletePicked() {
        switch model.pick {
        case .room(let id): model.deleteRoom(id)
        case .corner(let id, let k): model.deleteCorner(id, k)
        case .sensor(let id): model.unplace(id)
        case .outline: model.removeOutline()
        case .outlineCorner(let k): model.deleteOutlineCorner(k)
        case .ac, nil: break
        }
    }
}

// MARK: - Inspector

/// The picked room or unit, or the plan as a whole, and the thermometers.
struct EditorInspector: View {
    let model: PlanEditorModel

    var body: some View {
        Form {
            switch model.pick {
            case .room(let id), .corner(let id, _):
                if let r = model.room(id) { RoomSection(model: model, room: r) }
            case .ac(let name):
                #if !STANDALONE
                if let a = model.doc.airConditioners[name] { AcSection(model: model, name: name, ac: a) }
                #else
                PlanSection(model: model)
                #endif
            case .outline, .outlineCorner:
                OutlineSection(model: model)
            case .sensor, nil:
                PlanSection(model: model)
            }
            SensorsSection(model: model)
            if model.picture != nil { PictureSection(model: model) }
        }
        .formStyle(.grouped)
    }
}

private struct PlanSection: View {
    let model: PlanEditorModel

    var body: some View {
        Section("Plan") {
            TextField("Title", text: Binding(get: { model.doc.title ?? "" }, set: { model.setTitle($0) }), prompt: Text("Thermometers"))
            HStack {
                Button("Add Room") { model.addRoomInMiddle() }
                Button("Fit to Plan") { model.fitToContent() }
                    .disabled(model.doc.contentBounds == nil)
                    .help("Frame the drawing around the rooms and thermometers")
            }
            if model.plan.outline.isEmpty {
                Button("Add Outer Walls") { model.outlineAroundRooms() }
                    .disabled(model.plan.rooms.isEmpty)
                    .help("Draw the outer walls along the outside edge of the rooms")
            } else {
                Button("Edit Outer Walls") { model.pick = .outline }
            }
        }
        if !model.plan.rooms.isEmpty {
            Section("Rooms") {
                ForEach(model.plan.rooms) { r in
                    Button {
                        model.pick = .room(r.id)
                    } label: {
                        HStack {
                            Text(r.name)
                            Spacer()
                            if r.outside { Text("Outside").foregroundStyle(.secondary) }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }
}

private struct RoomSection: View {
    let model: PlanEditorModel
    let room: PlanDoc.Room

    var body: some View {
        Section("Room") {
            TextField("Name", text: Binding(get: { room.name }, set: { v in model.updateRoom(room.id, kind: "name") { $0.name = v } }))
            Toggle("Outside (balcony, loggia)", isOn: Binding(get: { room.outside }, set: { v in model.updateRoom(room.id, kind: "outside") { $0.outside = v } }))
            Toggle("Small name", isOn: Binding(get: { room.small }, set: { v in model.updateRoom(room.id, kind: "small") { $0.small = v } }))
            Picker("Name direction", selection: Binding(get: { room.labelAngle ?? 0 }, set: { v in model.updateRoom(room.id, kind: "angle") { $0.labelAngle = v == 0 ? nil : v } })) {
                Text("Across").tag(0.0)
                Text("Up").tag(-90.0)
                Text("Down").tag(90.0)
            }
            if room.label != nil {
                Button("Name in the Middle") { model.updateRoom(room.id, kind: "label") { $0.label = nil } }
            }
            LabeledContent("Corners", value: "\(room.points.count)")
            if case .corner(_, let k) = model.pick {
                Button("Delete Corner") { model.deleteCorner(room.id, k) }
                    .disabled(room.points.count <= 3)
            }
            HStack {
                Button("Delete Room", role: .destructive) { model.deleteRoom(room.id) }
                Spacer()
                Button("Done") { model.pick = nil }
            }
        }
    }
}

/// The outer walls: the heat map takes the outside temperature through
/// them, so a room by an outer wall leans toward it.
private struct OutlineSection: View {
    let model: PlanEditorModel

    var body: some View {
        Section {
            LabeledContent("Corners", value: "\(model.plan.outline.count)")
            Button("Redraw Around Rooms") { model.outlineAroundRooms() }
                .disabled(model.plan.rooms.isEmpty)
                .help("Draw the outer walls again along the outside edge of the rooms")
            if case .outlineCorner(let k) = model.pick {
                Button("Delete Corner") { model.deleteOutlineCorner(k) }
                    .disabled(model.plan.outline.count <= 3)
            }
            HStack {
                Button("Remove Outer Walls", role: .destructive) { model.removeOutline() }
                Spacer()
                Button("Done") { model.pick = nil }
            }
        } header: {
            Text("Outer walls")
        } footer: {
            Text("Drag a corner or a wall. Double-click a wall to add a corner, a corner to delete it. The heat map takes the outside temperature through these walls.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }
}

#if !STANDALONE
private struct AcSection: View {
    let model: PlanEditorModel
    let name: String
    let ac: PlanDoc.AcPlace

    var body: some View {
        Section("Air conditioner") {
            LabeledContent("Name", value: name)
            Picker("Blows", selection: Binding(get: { ac.angle }, set: { model.turnAc(name, $0) })) {
                Text("Down").tag(0.0)
                Text("Left").tag(90.0)
                Text("Up").tag(180.0)
                Text("Right").tag(270.0)
                if ![0.0, 90, 180, 270].contains(ac.angle) { Text("\(Int(ac.angle))°").tag(ac.angle) }
            }
            Button("Done") { model.pick = nil }
        }
    }
}
#endif

private struct SensorsSection: View {
    let model: PlanEditorModel

    var body: some View {
        Section {
            if model.sensorIDs.isEmpty {
                Text("No thermometers heard yet. Keep them near this Mac.")
                    .foregroundStyle(.secondary)
            }
            ForEach(model.sensorIDs, id: \.self) { id in
                SensorRow(model: model, id: id)
            }
        } header: {
            Text("Thermometers")
        } footer: {
            Text("A thermometer is known by the four characters on its display. Warm one in your hand to see which it is.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }
}

private struct SensorRow: View {
    let model: PlanEditorModel
    let id: String

    var body: some View {
        let s = model.doc.sensors[id]
        let heard = model.heard(id)
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(id).font(.body.monospaced().weight(.semibold))
                if let heard {
                    Text(String(format: "%.1f°  %.0f%%", heard.temperature, heard.humidity))
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                } else {
                    Text("not heard").foregroundStyle(.tertiary)
                }
                Spacer()
                if s?.placed == true {
                    Button("Remove") { model.unplace(id) }
                        .help("Take it off the plan")
                } else {
                    Button("Place") { model.place(id) }
                        .help("Put it on the plan, in the picked room")
                }
            }
            TextField("Name", text: Binding(get: { s?.name ?? "" }, set: { model.rename(id, $0) }), prompt: Text("Name"))
                .labelsHidden()
            if heard == nil, s != nil {
                Button("Forget", role: .destructive) { model.forget(id) }
                    .buttonStyle(.link)
                    .font(.caption)
            }
        }
        .padding(.vertical, 2)
        .listRowBackground(model.pick == .sensor(id) ? Color.accentColor.opacity(0.15) : nil)
    }
}

private struct PictureSection: View {
    let model: PlanEditorModel

    var body: some View {
        Section("Picture") {
            Slider(value: Bindable(model).pictureOpacity, in: 0.1...1) { Text("Opacity") }
            HStack {
                Text("Size")
                Spacer()
                Button { model.scalePicture(1 / 1.1) } label: { Image(systemName: "minus.magnifyingglass") }
                    .help("Smaller")
                Button { model.scalePicture(1.1) } label: { Image(systemName: "plus.magnifyingglass") }
                    .help("Larger")
            }
            Button("Remove Picture", role: .destructive) { model.removePicture() }
        }
    }
}

// MARK: - Snapshot

extension PlanEditorWindow {
    /// `-snapshotEditor YES` with `-snapshot <name.png>`: the editor's
    /// drawing of the current config, with the first room picked, as a
    /// picture in the app's temporary folder, and the config it would keep
    /// next to it. For a look without a screen.
    static func snapshot(store: Store, to path: String) {
        let model = PlanEditorModel(doc: current())
        if let first = model.plan.rooms.first { model.pick = .room(first.id) }
        let view = PlanCanvas(model: model).frame(width: 1100, height: 760)
        let r = ImageRenderer(content: view)
        r.scale = 2
        if let img = r.nsImage, let tiff = img.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff),
           let png = rep.representation(using: .png, properties: [:]) {
            let name = (path as NSString).lastPathComponent
            try? png.write(to: FileManager.default.temporaryDirectory.appendingPathComponent(name))
            if let json = try? model.doc.json() {
                try? json.write(to: FileManager.default.temporaryDirectory.appendingPathComponent(name + ".json"))
            }
        }
        NSApp.terminate(nil)
    }
}
