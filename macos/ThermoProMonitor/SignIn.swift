#if !STANDALONE
import SwiftUI
import WebKit

/// The server's own sign-in page, in a sheet. A server that lets only
/// signed-in people change the air conditioners has a proxy in front of it
/// (such as oauth2-proxy with a login page); once the page is back on the
/// server, past the proxy's pages, the cookies WebKit got are the session.
struct SignInSheet: View {
    @Environment(Store.self) private var store
    let url: URL

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Sign in to change the air conditioners").font(.headline)
                Spacer()
                Button("Cancel") { store.signingIn = false }
                    .keyboardShortcut(.cancelAction)
            }
            .padding(12)
            Divider()
            SignInPage(url: url) { store.finishSignIn() }
        }
        .frame(width: 520, height: 640)
    }
}

private struct SignInPage: NSViewRepresentable {
    let url: URL
    let done: @MainActor () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(start: url, done: done) }

    func makeNSView(context: Context) -> WKWebView {
        let web = WKWebView(frame: .zero, configuration: WKWebViewConfiguration())
        web.navigationDelegate = context.coordinator
        web.load(URLRequest(url: url))
        return web
    }

    func updateNSView(_: WKWebView, context _: Context) {}

    @MainActor
    final class Coordinator: NSObject, WKNavigationDelegate {
        let start: URL
        let done: @MainActor () -> Void

        init(start: URL, done: @escaping @MainActor () -> Void) {
            self.start = start
            self.done = done
        }

        // The page is back on the server, past the proxy's own pages
        // (/oauth2/...): the sign-in is over. Whether it worked, the store
        // asks the server.
        func webView(_ web: WKWebView, didFinish _: WKNavigation!) {
            guard let now = web.url, now.host == start.host, !now.path.hasPrefix("/oauth2") else { return }
            done()
        }
    }
}
#endif
