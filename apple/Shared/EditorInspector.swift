import SwiftUI

/// The picked room, or the plan as a whole, and the thermometers.
struct EditorInspector: View {
    let model: PlanEditorModel

    var body: some View {
        Form {
            switch model.pick {
            case .room(let id), .corner(let id, _):
                if let r = model.room(id) { RoomSection(model: model, room: r) }
            case .outline, .outlineCorner:
                OutlineSection(model: model)
            case .sensor, nil:
                PlanSection(model: model)
            }
            SensorsSection(model: model)
            if model.picture != nil { PictureSection(model: model) }
        }
        .formStyle(.grouped)
        #if os(iOS)
        // Each button of a row acts by itself, not the whole row.
        .buttonStyle(.borderless)
        #endif
    }
}

/// A text field with its title next to it: a form on iOS shows the title
/// only inside an empty field.
private struct FormField: View {
    let title: String
    @Binding var text: String
    var prompt: String?

    var body: some View {
        #if os(macOS)
        TextField(title, text: $text, prompt: prompt.map { Text($0) })
        #else
        LabeledContent(title) {
            TextField(title, text: $text, prompt: prompt.map { Text($0) })
                .multilineTextAlignment(.trailing)
        }
        #endif
    }
}

private struct PlanSection: View {
    let model: PlanEditorModel

    var body: some View {
        Section("Plan") {
            FormField(title: "Title", text: Binding(get: { model.doc.title ?? "" }, set: { model.setTitle($0) }), prompt: "Thermometers")
            HStack {
                Button("Add room") { model.addRoomInMiddle() }
                Button("Fit to plan") { model.fitToContent() }
                    .disabled(model.doc.contentBounds == nil)
                    .help("Frame the drawing around the rooms and thermometers")
            }
            if model.plan.outline.isEmpty {
                Button("Add outer walls") { model.outlineAroundRooms() }
                    .disabled(model.plan.rooms.isEmpty)
                    .help("Draw the outer walls along the outside edge of the rooms")
            } else {
                Button("Edit outer walls") { model.pick = .outline }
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
            FormField(title: "Name", text: Binding(get: { room.name }, set: { v in model.updateRoom(room.id, kind: "name") { $0.name = v } }))
            Toggle("Outside (balcony, loggia)", isOn: Binding(get: { room.outside }, set: { v in model.updateRoom(room.id, kind: "outside") { $0.outside = v } }))
            Toggle("Small name", isOn: Binding(get: { room.small }, set: { v in model.updateRoom(room.id, kind: "small") { $0.small = v } }))
            Picker("Name direction", selection: Binding(get: { room.labelAngle ?? 0 }, set: { v in model.updateRoom(room.id, kind: "angle") { $0.labelAngle = v == 0 ? nil : v } })) {
                Text("Across").tag(0.0)
                Text("Up").tag(-90.0)
                Text("Down").tag(90.0)
            }
            if room.label != nil {
                Button("Name in the middle") { model.updateRoom(room.id, kind: "label") { $0.label = nil } }
            }
            LabeledContent("Corners", value: "\(room.points.count)")
            if case .corner(_, let k) = model.pick {
                Button("Delete corner") { model.deleteCorner(room.id, k) }
                    .disabled(room.points.count <= 3)
            }
            HStack {
                Button("Delete room", role: .destructive) { model.deleteRoom(room.id) }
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
    #if os(macOS)
    private static let how = "Drag a corner or a wall. Double-click a wall to add a corner, a corner to delete it."
    #else
    private static let how = "Drag a corner or a wall. Touch and hold a wall to add a corner."
    #endif

    var body: some View {
        Section {
            LabeledContent("Corners", value: "\(model.plan.outline.count)")
            Button("Redraw around rooms") { model.outlineAroundRooms() }
                .disabled(model.plan.rooms.isEmpty)
                .help("Draw the outer walls again along the outside edge of the rooms")
            if case .outlineCorner(let k) = model.pick {
                Button("Delete corner") { model.deleteOutlineCorner(k) }
                    .disabled(model.plan.outline.count <= 3)
            }
            HStack {
                Button("Remove outer walls", role: .destructive) { model.removeOutline() }
                Spacer()
                Button("Done") { model.pick = nil }
            }
        } header: {
            Text("Outer walls")
        } footer: {
            Text("\(Self.how) The heat map takes the outside temperature through these walls.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }
}

private struct SensorsSection: View {
    @Environment(Store.self) private var store
    let model: PlanEditorModel

    var body: some View {
        Section {
            if model.heard.isEmpty, store.source == .local, let problem = store.bluetooth {
                VStack(alignment: .leading, spacing: 6) {
                    Text(problem).foregroundStyle(.secondary)
                    if store.bluetoothAsk { Button("Allow Bluetooth…") { store.allowBluetooth() } }
                    if store.bluetoothDenied { Button("Open \(Platform.settings)") { BluetoothAccess.openSettings() } }
                }
            } else if model.sensorIDs.isEmpty {
                Text("No thermometers heard yet. Switch one on, or bring it closer to \(Platform.device).")
                    .foregroundStyle(.secondary)
            } else {
                Label {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Which one is which?").font(.headline)
                        Text("Compare the four characters with the ones on the display. Or hold a thermometer in your hand: in a minute or so its row lights up here.")
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                } icon: {
                    Image(systemName: "hand.raised").foregroundStyle(.tint)
                }
            }
            ForEach(model.sensorIDs, id: \.self) { id in
                SensorRow(model: model, id: id)
            }
            if !model.doc.ignored.isEmpty {
                DisclosureGroup("Ignored: \(model.doc.ignored.count)") {
                    ForEach(model.doc.ignored.sorted(), id: \.self) { id in
                        HStack {
                            Text(id).font(.body.monospaced())
                            if let name = model.doc.sensors[id]?.name { Text(name).foregroundStyle(.secondary) }
                            Spacer()
                            Button("Show again") { model.stopIgnoring(id) }
                        }
                    }
                }
            }
        } header: {
            Text("Thermometers")
        } footer: {
            Text("ThermoPro thermometers in range appear here by themselves, with no pairing. One that is not yours, such as a neighbor's? Ignore it in its menu.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }
}

private struct SensorRow: View {
    let model: PlanEditorModel
    let id: String
    @State private var naming = false
    @State private var deleting = false
    @FocusState private var focused: Bool

    var body: some View {
        let s = model.doc.sensors[id]
        let heard = model.heard(id)
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(id).font(.body.monospaced().weight(.semibold))
                if let heard {
                    Text("\(Degrees.text(heard.temperature))  \(Int(heard.humidity.rounded()))%")
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                } else {
                    Label("Offline", systemImage: "antenna.radiowaves.left.and.right.slash")
                        .foregroundStyle(.secondary)
                        .help("Not heard in the last ten minutes: out of range, or the battery is empty. It keeps its place and its history.")
                }
                if let rssi = heard?.rssi {
                    Image(systemName: "cellularbars", variableValue: min(1, max(0.25, Double(rssi + 95) / 35)))
                        .foregroundStyle(.secondary)
                        .help("Signal \(rssi) dBm: the closer the thermometer, the stronger")
                }
                Spacer()
                if s?.placed == true {
                    Button("Remove") { model.unplace(id) }
                        .help("Take it off the plan")
                } else {
                    Button("Place") { model.place(id) }
                        .help("Put it on the plan, in the picked room")
                }
                Menu {
                    Button("Ignore this thermometer") { model.ignore(id) }
                    Divider()
                    Button("Delete…", role: .destructive) { deleting = true }
                } label: {
                    Image(systemName: "ellipsis")
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .help("Ignore it, if it is not yours, or delete it")
                .accessibilityLabel("More for \(s?.name ?? id)")
            }
            if model.inHand == id {
                Label(String(format: "Warming up, +%.1f°: this is the one in your hand", Degrees.difference(model.rise(id))), systemImage: "hand.raised.fill")
                    .font(.callout.weight(.medium))
                    .foregroundStyle(Palette.warm)
            }
            // An empty field without a label in a form looks like gray text,
            // so a thermometer without a name gets a button.
            if naming || s?.name != nil {
                TextField("Name", text: Binding(get: { s?.name ?? "" }, set: { model.rename(id, $0) }), prompt: Text("For example, Bedroom"))
                    .labelsHidden()
                    .textFieldStyle(.roundedBorder)
                    .focused($focused)
                    .onSubmit { focused = false }
                    .onAppear { if naming { focused = true } }
                    // Also keeps the field while a name is being replaced.
                    .onChange(of: focused) { naming = focused }
            } else {
                Button {
                    naming = true
                } label: {
                    Label("Give it a name…", systemImage: "pencil")
                }
                #if os(macOS)
                .buttonStyle(.link)
                #endif
            }
        }
        .padding(.vertical, 2)
        .confirmationDialog("Delete \(s?.name ?? id) and its history?", isPresented: $deleting) {
            Button("Delete", role: .destructive) { model.delete(id) }
        } message: {
            Text("Its name, its place and all its recorded readings are deleted when you press Use this plan. After that, it cannot be undone. A thermometer that is still in range comes back as a new one. To keep it out, ignore it instead.")
        }
        .listRowBackground(model.inHand == id ? Palette.warm.opacity(0.18) : model.pick == .sensor(id) ? Color.accentColor.opacity(0.15) : nil)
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
            Button("Remove picture", role: .destructive) { model.removePicture() }
        }
    }
}
