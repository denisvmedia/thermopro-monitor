import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// The floor plan editor on the whole screen: the plan on top with its
/// tools under it, and what is picked below; next to it where the window is
/// wide. The drawing and the settings are the Mac editor's.
struct EditorScreen: View {
    @Environment(Store.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var model = PlanEditorModel(doc: PlanEditorModel.current())
    @State private var message: String?
    @State private var guide = false
    @State private var leaving = false
    @State private var importing: Importing?
    @State private var photos = false
    @State private var photo: PhotosPickerItem?
    @State private var camera = false
    @State private var keeping = false
    @State private var incoming: IncomingPlan?

    private enum Importing { case config, picture }

    var body: some View {
        NavigationStack {
            GeometryReader { geo in
                let wide = geo.size.width >= 700
                if wide {
                    HStack(spacing: 0) {
                        drawing
                        Divider()
                        EditorInspector(model: model).frame(width: min(360, geo.size.width * 0.4))
                    }
                } else {
                    VStack(spacing: 0) {
                        drawing.frame(height: geo.size.height * 0.56)
                        Divider()
                        EditorInspector(model: model)
                    }
                }
            }
            .navigationTitle("Floor plan")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { toolbar }
        }
        .task { await model.listen(to: store) }
        .onAppear {
            model.load(PlanEditorModel.current(), asSaved: true)
            model.startIfEmpty()
            guide = model.starter != nil
            if Pictures.screen == "editor" {
                model.load(Pictures.plan, asSaved: true)
                guide = false
                if let kitchen = model.plan.rooms.first(where: { $0.id == "kitchen" }) { model.pick = .room(kitchen.id) }
            }
        }
        .interactiveDismissDisabled()
        .confirmationDialog("Close without keeping the plan?", isPresented: $leaving, titleVisibility: .visible) {
            Button("Close without keeping", role: .destructive) { dismiss() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Your changes are lost. To keep them, tap Use plan.")
        }
        .confirmPlan($incoming, message: "This replaces the plan in the editor.") { plan in
            model.load(plan.doc)
            (message, guide) = (nil, false)
        }
        .fileImporter(isPresented: Binding(get: { importing != nil }, set: { if !$0 { importing = nil } }),
                      allowedContentTypes: importing == .picture ? [.image] : [.json], onCompletion: opened(importing))
        .photosPicker(isPresented: $photos, selection: $photo, matching: .images)
        .onChange(of: photo) { _, item in
            guard let item else { return }
            photo = nil
            Task {
                if let data = try? await item.loadTransferable(type: Data.self) { trace(data) } else { message = "Could not open this picture." }
            }
        }
        .fullScreenCover(isPresented: $camera) {
            Camera { data in if let data { trace(data) } }.ignoresSafeArea()
        }
    }

    private var drawing: some View {
        VStack(spacing: 0) {
            if let message {
                HStack(alignment: .firstTextBaseline) {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    Text(message).font(.footnote)
                    Spacer()
                    Button("OK") { self.message = nil }
                }
                .padding(12)
                .background(.orange.opacity(0.12))
            }
            if guide {
                TouchGuide(model: model) { withAnimation { guide = false } }
                    .transition(.move(edge: .top).combined(with: .opacity))
            }
            PlanCanvas(model: model)
                .accessibilityLabel("Floor plan")
                .accessibilityHint("The rooms and thermometers are also in the list.")
            tools
        }
        .clipped()
    }

    // MARK: The tools

    private var tools: some View {
        HStack(spacing: 0) {
            tool("arrow.uturn.backward", "Undo", on: model.canUndo) { model.undo() }
                .keyboardShortcut("z", modifiers: .command)
            tool("arrow.uturn.forward", "Redo", on: model.canRedo) { model.redo() }
                .keyboardShortcut("z", modifiers: [.command, .shift])
            tool("plus.square.dashed", model.drawing ? "Drag it" : "Draw room", chosen: model.drawing) { model.drawing.toggle() }
            tool("squareshape.split.3x3", "Grid", chosen: model.snap) { model.snap.toggle() }
                .accessibilityHint("Keep corners on the grid and on the corners of other rooms")
            Menu {
                Button("Choose a photo", systemImage: "photo.on.rectangle") { photos = true }
                if UIImagePickerController.isSourceTypeAvailable(.camera) {
                    Button("Take a photo", systemImage: "camera") { camera = true }
                }
                Button("Choose a file", systemImage: "folder") { importing = .picture }
            } label: {
                face("photo", "Trace", chosen: false)
            }
            .tint(.primary)
            .accessibilityHint("Put a picture of the floor plan under the rooms, to draw over it")
        }
        .padding(.horizontal, 6)
        .background(.bar)
    }

    private func tool(_ symbol: String, _ title: String, on: Bool = true, chosen: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) { face(symbol, title, chosen: chosen) }
            .buttonStyle(.plain)
            .disabled(!on)
            .opacity(on ? 1 : 0.35)
            .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    private func face(_ symbol: String, _ title: String, chosen: Bool) -> some View {
        VStack(spacing: 3) {
            Image(systemName: symbol).font(.body.weight(.medium)).frame(height: 22)
            Text(title).font(.caption2).lineLimit(1).minimumScaleFactor(0.8)
        }
        .foregroundStyle(chosen ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
        .frame(maxWidth: .infinity, minHeight: 50)
        .contentShape(Rectangle())
    }

    @ToolbarContentBuilder private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) {
            Button("Close") { if model.unsaved { leaving = true } else { dismiss() } }
        }
        ToolbarItem(placement: .primaryAction) {
            Menu {
                Button(guide ? "Hide the guide" : "Show the guide", systemImage: "questionmark.circle") { withAnimation { guide.toggle() } }
                Divider()
                Button("Open a config file", systemImage: "folder") { importing = .config }
                Button("Paste a config", systemImage: "doc.on.clipboard") { paste() }
                Button("Copy Config", systemImage: "doc.on.doc") { copy() }
                if let file = model.doc.file {
                    ShareLink("Send this plan", item: file)
                }
            } label: {
                Label("More", systemImage: "ellipsis.circle")
            }
        }
        ToolbarItem(placement: .confirmationAction) {
            Button("Use plan") { keep() }
                .fontWeight(.semibold)
                .disabled(keeping)
                .keyboardShortcut("s", modifiers: .command)
        }
    }

    private func keep() {
        keeping = true
        Task {
            do {
                try await model.keep(in: store)
                dismiss()
            } catch {
                message = "The plan was not kept: \(Store.text(error))"
            }
            keeping = false
        }
    }

    private func opened(_ what: Importing?) -> (Result<URL, Error>) -> Void {
        { result in
            guard case .success(let url) = result else { return }
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            guard let data = try? Data(contentsOf: url) else { return message = "Could not open \(url.lastPathComponent)." }
            if what == .picture { trace(data) } else { load(data, from: url.lastPathComponent) }
        }
    }

    private func paste() {
        guard let text = UIPasteboard.general.string else { return message = "The clipboard has no text." }
        load(Data(text.utf8), from: "The text on the clipboard")
    }

    private func copy() {
        do {
            UIPasteboard.general.string = String(decoding: try model.doc.json(), as: UTF8.self)
        } catch {
            message = "Could not copy the config: \(Store.text(error))"
        }
    }

    private func load(_ data: Data, from name: String) {
        do {
            incoming = try IncomingPlan(data)
        } catch {
            message = "\(name) is not a plan: \(Store.text(error))"
        }
    }

    private func trace(_ data: Data) {
        do { try model.setPicture(data) } catch { message = "Could not open this picture." }
    }
}

extension PlanDoc {
    /// The config as a file to send to another device or a server.
    var file: URL? {
        guard let data = try? json() else { return nil }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("HeatPlan config.json")
        guard (try? data.write(to: url, options: .atomic)) != nil else { return nil }
        return url
    }
}

/// The way from the starter plan to one's own home, one step at a time.
private struct TouchGuide: View {
    let model: PlanEditorModel
    let close: () -> Void

    private var steps: [(title: String, text: String, done: Bool)] {
        [("Shape the rooms", "Tap a room, then drag it or its corners. Touch and hold a wall for a new corner. Pinch to zoom.", model.shaped),
         ("Add and name them", "Draw room adds one. The name of the picked room is below.", model.named),
         ("Place the thermometers", "Tap Place in the list, then drag the thermometer to its spot.", model.placedAny),
         ("Keep the plan", "Tap Use plan. You can change it at any time.", !model.dirty)]
    }

    var body: some View {
        let at = steps.firstIndex { !$0.done } ?? steps.count - 1
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "\(at + 1).circle.fill").font(.title3).foregroundStyle(.tint).accessibilityLabel("Step \(at + 1) of \(steps.count)")
            VStack(alignment: .leading, spacing: 2) {
                Text(steps[at].title).font(.subheadline.weight(.semibold))
                Text(steps[at].text).font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                if at == 0, !model.plan.rooms.isEmpty {
                    Button("Start from an empty sheet") { model.clearPlan() }.font(.footnote).frame(minHeight: 32)
                }
            }
            Spacer(minLength: 0)
            Button(action: close) { Image(systemName: "xmark").frame(width: 44, height: 32).contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityLabel("Hide the guide")
        }
        .padding(.leading, 12)
        .padding(.vertical, 8)
        .background(Color.accentColor.opacity(0.08))
        .animation(.snappy, value: at)
    }
}

/// The camera, for a photo of a paper plan.
private struct Camera: UIViewControllerRepresentable {
    let taken: (Data?) -> Void
    @Environment(\.dismiss) private var dismiss

    func makeCoordinator() -> Coordinator { Coordinator(taken: { taken($0); dismiss() }) }

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let c = UIImagePickerController()
        c.sourceType = .camera
        c.delegate = context.coordinator
        return c
    }

    func updateUIViewController(_: UIImagePickerController, context _: Context) {}

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let taken: (Data?) -> Void
        init(taken: @escaping (Data?) -> Void) { self.taken = taken }

        func imagePickerController(_: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            taken((info[.originalImage] as? UIImage)?.jpegData(compressionQuality: 0.85))
        }

        func imagePickerControllerDidCancel(_: UIImagePickerController) { taken(nil) }
    }
}
