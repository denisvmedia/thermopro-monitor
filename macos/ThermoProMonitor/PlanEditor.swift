import SwiftUI
import WebKit

/// The web page's plan editor over Bluetooth, where no server serves it:
/// the same page in a sheet, with its API answered by this app's own
/// service. "Use This Plan" keeps the config the page would copy, as the
/// app's config file.
struct PlanEditorSheet: View {
    @Environment(Store.self) private var store
    @State private var web: WKWebView?

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Edit the floor plan").font(.headline)
                Text("Draw the rooms, then place the thermometers.")
                    .foregroundStyle(.secondary)
                Spacer()
                Button("Cancel") { store.editingPlan = false }
                    .keyboardShortcut(.cancelAction)
                Button("Use This Plan") { keep() }
                    .keyboardShortcut(.defaultAction)
                    .disabled(web == nil)
            }
            .padding(12)
            Divider()
            PlanEditorPage(store: store) { web = $0 }
        }
        .frame(minWidth: 1000, idealWidth: 1200, minHeight: 680, idealHeight: 820)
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
            store.usePlan(json)
        }
    }
}

struct PlanEditorPage: NSViewRepresentable {
    static let scheme = "thermopro-app"
    let store: Store
    let ready: @MainActor (WKWebView) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(store: store, ready: ready) }

    func makeNSView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(context.coordinator, forURLScheme: Self.scheme)
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = context.coordinator
        web.load(URLRequest(url: URL(string: "\(Self.scheme)://plan/")!))
        return web
    }

    func updateNSView(_: WKWebView, context _: Context) {}

    @MainActor
    final class Coordinator: NSObject, WKURLSchemeHandler, WKNavigationDelegate {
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

extension PlanEditorSheet {
    /// `-snapshotEditor YES` with `-snapshot <name.png>`: the editor page in
    /// a window off the screen, as a picture, and the config "Use This
    /// Plan" would keep, as <name.png>.json. Then quits.
    @MainActor
    static func snapshot(store: Store, to path: String) {
        let coordinator = PlanEditorPage.Coordinator(store: store) { _ in }
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(coordinator, forURLScheme: PlanEditorPage.scheme)
        let size = NSSize(width: 1200, height: 800)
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
