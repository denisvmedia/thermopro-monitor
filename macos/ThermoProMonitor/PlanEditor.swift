import SwiftUI
import UniformTypeIdentifiers

/// The floor plan editor: rooms drawn over an optional picture of the
/// plan, the thermometers placed in them, and the names. "Use this plan"
/// keeps the result as this app's config file, the same JSON the server
/// reads.
struct PlanEditorWindow: View {
    static let id = "plan-editor"
    @Environment(Store.self) private var store
    @State private var model = PlanEditorModel(doc: PlanEditorWindow.current())
    @State private var message: String?
    @State private var guide = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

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
        return PlanEditorModel.current()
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
                if guide {
                    PlanGuide(model: model) { guide = false }
                        .transition(.move(edge: .top).combined(with: .opacity))
                }
                PlanCanvas(model: model)
                    .frame(minWidth: 560, minHeight: 260)
                hint
            }
            // Also for the texts above and below: asked for its smallest
            // size, the window would otherwise wrap them letter by letter
            // and grow far past the screen.
            .frame(minWidth: 560)
            // The guide slides from under the toolbar, and the drawing makes
            // room for it.
            .clipped()
            .animation(reduceMotion ? nil : .smooth(duration: 0.35), value: guide)
            EditorInspector(model: model)
                .frame(minWidth: 300, idealWidth: 330, maxWidth: 420)
        }
        .navigationTitle("Floor plan")
        .navigationSubtitle(model.dirty ? "Edited" : "")
        .toolbar { toolbar }
        .task { await model.listen(to: store) }
        .modifier(KeepQuestion(unsaved: model.unsaved))
        .onAppear {
            model.load(Self.current(), asSaved: true)
            model.startIfEmpty()
            // A moment after the window, so it is seen coming.
            if model.starter != nil {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { guide = true }
            } else {
                guide = false
            }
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
                Label("Draw room", systemImage: "plus.square.dashed").labelStyle(.titleAndIcon)
            }
            .help("Drag a rectangle on the plan to add a room")
            Toggle(isOn: Bindable(model).snap) {
                Label("Snap to grid", systemImage: "squareshape.split.3x3").labelStyle(.titleAndIcon)
            }
            .help("Keep corners on the grid and on the corners of other rooms")
            Button { tracePicture() } label: { Label("Trace picture…", systemImage: "photo").labelStyle(.titleAndIcon) }
                .help("Put a picture of the floor plan under the rooms, to draw over it")
        }
        ToolbarItemGroup(placement: .primaryAction) {
            Toggle(isOn: $guide) {
                Label("Guide", systemImage: "questionmark.circle").labelStyle(.titleAndIcon)
            }
            .help("Show how to draw a plan, step by step")
            Menu {
                Button("Open config…") { openConfig() }
                Button("Paste config") { pasteConfig() }
                Divider()
                Button("Copy config") { copyConfig() }
            } label: {
                Label("Config", systemImage: "doc.text").labelStyle(.titleAndIcon)
            }
            .help("Start from a config.json, or copy this one for a server")
            Button("Use this plan") { keep() }
                .keyboardShortcut("s", modifiers: .command)
                .buttonStyle(.borderedProminent)
                .help("Keep the plan and the names as this app's config (Command-S)")
        }
    }

    private func keep() {
        Task {
            do {
                try await model.keep(in: store)
                message = nil
                close()
            } catch {
                message = "The plan was not kept: \(Store.text(error))"
            }
        }
    }

    /// Closes the window for good. `dismissWindow` would still ask about a
    /// plan that was not kept: the question learns only with the next
    /// drawing that it was.
    private func close() {
        NSApp.windows.first { $0.identifier?.rawValue.hasPrefix(Self.id) == true }?.close()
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

/// Asks before the window closes with a plan that was not kept. macOS 14
/// has no such question for a SwiftUI window.
private struct KeepQuestion: ViewModifier {
    let unsaved: Bool

    func body(content: Content) -> some View {
        if #available(macOS 15, *) {
            content.dismissalConfirmationDialog("Close without keeping the plan?", shouldPresent: unsaved) {
                Button("Close without keeping", role: .destructive) {}
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("Your changes are lost. To keep them, press Use this plan.")
            }
        } else {
            content
        }
    }
}

// MARK: - Guide

/// How to get from the starter plan to one's own home, over the drawing.
/// A step gets its check mark once it is done.
private struct PlanGuide: View {
    let model: PlanEditorModel
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text("Turn this plan into your home").font(.headline)
                if !model.plan.rooms.isEmpty {
                    Button("Start from an empty sheet") { model.clearPlan() }
                        .buttonStyle(.link)
                        .help("Remove all rooms. Undo brings them back.")
                }
                Spacer()
                Button(action: close) { Image(systemName: "xmark") }
                    .buttonStyle(.borderless)
                    .help("Hide the guide. The Guide button brings it back.")
                    .accessibilityLabel("Hide the guide")
            }
            HStack(alignment: .top, spacing: 16) {
                step(1, "Shape the rooms", "Click a room, then drag it or its corners. Double-click a wall for a new corner.", done: model.shaped)
                step(2, "Add and name them", "Draw room adds one, the Delete key removes one. The name is on the right.", done: model.named)
                step(3, "Place the thermometers", "Press Place in the list on the right, then drag the thermometer to its spot.", done: model.placedAny)
                step(4, "Keep the plan", "Press Use this plan, at the top right. You can change it at any time.", done: !model.dirty)
            }
        }
        .padding(12)
        .background(Color.accentColor.opacity(0.08))
    }

    private func step(_ n: Int, _ title: String, _ text: String, done: Bool) -> some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: done ? "checkmark.circle.fill" : "\(n).circle.fill")
                .font(.title3)
                .foregroundStyle(done ? Palette.ok : Color.accentColor)
                .accessibilityLabel(done ? "Done" : "Step \(n)")
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.callout.weight(.semibold))
                Text(text).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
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
