import SwiftUI
import UniformTypeIdentifiers
import WebKit

/// The web page's plan editor over Bluetooth, where no server serves it:
/// the same page in a window of its own, with its API answered by this app's own
/// service. "Use This Plan" keeps the config the page would copy, as the
/// app's config file.
struct PlanEditorWindow: View {
    static let id = "plan-editor"
    @Environment(Store.self) private var store
    @Environment(\.dismissWindow) private var dismissWindow
    @State private var web: WKWebView?

    var body: some View {
        VStack(spacing: 0) {
            if let error = store.error {
                Text(error).foregroundStyle(.red).font(.callout)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(8)
            }
            PlanEditorPage(store: store) { web = $0 }
        }
        .frame(minWidth: 1100, minHeight: 720)
        .navigationTitle("Floor Plan")
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                Button("Open Config…") { openConfig() }
                    .help("Start from a config.json, such as the one the server uses")
                Button("Paste Config") { pasteConfig() }
                    .help("Start from a config copied with Copy config on the web page")
                    .disabled(web == nil)
                Button("Copy Config") { copyConfig() }
                    .help("Copy the whole config, for the server's config file")
                    .disabled(web == nil)
                Button("Use This Plan") { keep() }
                    .keyboardShortcut("s", modifiers: .command)
                    .buttonStyle(.borderedProminent)
                    .help("Keep the plan and the names as this app's config (Command-S)")
                    .disabled(web == nil)
            }
        }
    }

    private func openConfig() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.json]
        guard panel.runModal() == .OK, let url = panel.url, store.useConfig(url) else { return }
        restartPage()
    }

    private func pasteConfig() {
        guard let text = NSPasteboard.general.string(forType: .string) else {
            store.error = "The clipboard has no text."
            return
        }
        do {
            try store.useConfig(Data(text.utf8))
            restartPage()
        } catch {
            store.error = "The clipboard has no config: it is not a JSON object."
        }
    }

    /// The page again, from the config just kept, without the drawing it
    /// had in its own storage.
    private func restartPage() {
        guard let web else { return }
        web.evaluateJavaScript("localStorage.removeItem('layout')") { _, _ in web.reload() }
    }

    /// The config for a server: this plan reaches the server's page only
    /// through the server's own config file.
    private func copyConfig() {
        web?.evaluateJavaScript("JSON.stringify(exportConfig(), null, 2)") { result, error in
            guard let json = result as? String else {
                store.error = "Could not read the plan: \(error?.localizedDescription ?? "no answer")"
                return
            }
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(json, forType: .string)
        }
    }

    private func keep() {
        guard let web else { return }
        web.evaluateJavaScript("JSON.stringify(exportConfig(), null, 2)") { result, error in
            guard let json = result as? String else {
                store.error = "Could not read the plan: \(error?.localizedDescription ?? "no answer")"
                return
            }
            // The page now starts from the config it made.
            web.evaluateJavaScript("localStorage.removeItem('layout')")
            if store.usePlan(json) { dismissWindow(id: Self.id) }
        }
    }
}

struct PlanEditorPage: NSViewRepresentable {
    static let scheme = "thermopro-app"
    let store: Store
    let ready: @MainActor (WKWebView) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(store: store, ready: ready) }

    func makeNSView(context: Context) -> WKWebView {
        let web = WKWebView(frame: .zero, configuration: Self.configuration(context.coordinator))
        web.navigationDelegate = context.coordinator
        web.uiDelegate = context.coordinator
        web.load(URLRequest(url: URL(string: "\(Self.scheme)://plan/")!))
        return web
    }

    func updateNSView(_: WKWebView, context _: Context) {}

    /// The window's toolbar has Copy Config and Use This Plan, so the
    /// page's own Copy config and its text box are hidden here.
    static func configuration(_ handler: Coordinator) -> WKWebViewConfiguration {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(handler, forURLScheme: scheme)
        let css = "#copy, #layoutOut { display: none !important; }"
        config.userContentController.addUserScript(WKUserScript(
            source: "document.head.appendChild(Object.assign(document.createElement('style'), {textContent: '\(css)'}));",
            injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        return config
    }

    @MainActor
    final class Coordinator: NSObject, WKURLSchemeHandler, WKNavigationDelegate, WKUIDelegate {
        let store: Store
        let ready: @MainActor (WKWebView) -> Void
        private var stopped = Set<ObjectIdentifier>()

        init(store: Store, ready: @escaping @MainActor (WKWebView) -> Void) {
            self.store = store
            self.ready = ready
        }

        func webView(_: WKWebView, start task: any WKURLSchemeTask) {
            guard let url = task.request.url else { return }
            if url.path == "/" || url.path.isEmpty {
                reply(task, url, 200, "text/html; charset=utf-8", Data(webPage().utf8))
                return
            }
            guard url.path.hasPrefix("/api/") else {
                reply(task, url, 404, "text/plain", Data())
                return
            }
            let path = url.path + (url.query.map { "?" + $0 } ?? "")
            Task {
                let data = await store.answer(path)
                guard !stopped.contains(ObjectIdentifier(task)) else { return }
                if let data {
                    reply(task, url, 200, "application/json", data)
                } else {
                    reply(task, url, 404, "text/plain", Data())
                }
            }
        }

        func webView(_: WKWebView, stop task: any WKURLSchemeTask) {
            stopped.insert(ObjectIdentifier(task))
        }

        private func reply(_ task: any WKURLSchemeTask, _ url: URL, _ status: Int, _ type: String, _ data: Data) {
            let head = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1",
                                       headerFields: ["Content-Type": type, "Cache-Control": "no-store"])!
            task.didReceive(head)
            task.didReceive(data)
            task.didFinish()
        }

        // "Trace a picture" asks for a file.
        func webView(_: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters,
                     initiatedByFrame _: WKFrameInfo, completionHandler: @escaping @MainActor ([URL]?) -> Void) {
            let panel = NSOpenPanel()
            panel.allowedContentTypes = [.image]
            panel.allowsMultipleSelection = parameters.allowsMultipleSelection
            panel.canChooseDirectories = false
            completionHandler(panel.runModal() == .OK ? panel.urls : nil)
        }

        // Open the page in its editing mode once it has the config.
        func webView(_ web: WKWebView, didFinish _: WKNavigation!) {
            web.evaluateJavaScript("""
            (function go(n) {
              if (typeof state !== "undefined" && state.editing) return;
              const b = document.getElementById("edit");
              if (b && typeof state !== "undefined" && state.cfg) b.click();
              if (n < 100) setTimeout(() => go(n + 1), 150);
            })(0);
            """)
            ready(web)
        }
    }
}

extension PlanEditorWindow {
    /// `-snapshotEditor YES` with `-snapshot <name.png>`: the editor page in
    /// a window off the screen, as a picture, and the config "Use This
    /// Plan" would keep, as <name.png>.json. Then quits.
    @MainActor
    static func snapshot(store: Store, to path: String) {
        let coordinator = PlanEditorPage.Coordinator(store: store) { _ in }
        let config = PlanEditorPage.configuration(coordinator)
        let size = NSSize(width: 1440, height: 900)
        let web = WKWebView(frame: NSRect(origin: .zero, size: size), configuration: config)
        web.navigationDelegate = coordinator
        let window = NSWindow(contentRect: NSRect(x: -20000, y: -20000, width: size.width, height: size.height),
                              styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = web
        window.orderFrontRegardless()
        web.load(URLRequest(url: URL(string: "\(PlanEditorPage.scheme)://plan/")!))
        let out = FileManager.default.temporaryDirectory.appendingPathComponent((path as NSString).lastPathComponent)
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) {
            _ = coordinator
            web.takeSnapshot(with: nil) { image, _ in
                if let tiff = image?.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff),
                   let png = rep.representation(using: .png, properties: [:]) {
                    try? png.write(to: out)
                }
                web.evaluateJavaScript("JSON.stringify(exportConfig(), null, 2)") { result, error in
                    let text = (result as? String) ?? "error: \(String(describing: error))"
                    try? text.write(to: out.appendingPathExtension("json"), atomically: true, encoding: .utf8)
                    NSApp.terminate(nil)
                }
            }
        }
    }
}
