import SwiftUI

/// About the app: its version, what it is not, and the open source
/// components in it with their licenses.
struct AboutWindow: View {
    static let id = "about"
    private static let source = URL(string: "https://github.com/denisvmedia/thermopro-monitor")!
    private let licenses = Licenses.load()
    @State private var search = ""

    private var shown: [Licenses.Component] {
        let all = licenses?.components ?? []
        return search.isEmpty ? all : all.filter { $0.name.localizedCaseInsensitiveContains(search) || $0.license.localizedCaseInsensitiveContains(search) }
    }

    private var version: String {
        let info = Bundle.main.infoDictionary ?? [:]
        return "Version \(info["CFBundleShortVersionString"] as? String ?? "") (\(info["CFBundleVersion"] as? String ?? ""))"
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .top, spacing: 18) {
                Image(nsImage: NSApp.applicationIconImage)
                    .resizable()
                    .frame(width: 84, height: 84)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 6) {
                    Text("HeatPlan").font(.title.weight(.semibold))
                    Text(version).foregroundStyle(.secondary).textSelection(.enabled)
                    Text(Legal.notice)
                        .font(.callout)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                    HStack(spacing: 16) {
                        Link("Source code", destination: Self.source)
                        Text(Bundle.main.infoDictionary?["NSHumanReadableCopyright"] as? String ?? "").foregroundStyle(.secondary)
                    }
                    .font(.callout)
                }
            }
            .padding(20)
            Divider()
            if let licenses {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Open source components").font(.headline)
                        Text("\(licenses.components.count) components. Open one to read its license.").font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    TextField("Search", text: $search).textFieldStyle(.roundedBorder).frame(width: 160)
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 12)
                List {
                    if search.isEmpty { Entry(name: "HeatPlan core", detail: "MIT", url: Self.source, text: licenses.app) }
                    ForEach(shown) { c in
                        Entry(name: c.version.isEmpty ? c.name : "\(c.name) \(c.version)", detail: c.license, url: URL(string: c.url), text: licenses.texts[c.text])
                    }
                }
                .listStyle(.inset)
            }
        }
        .frame(minWidth: 520, idealWidth: 580, minHeight: 440, idealHeight: 600)
    }

    private struct Entry: View {
        let name: String
        let detail: String
        let url: URL?
        let text: String
        @State private var open = false

        var body: some View {
            DisclosureGroup(isExpanded: $open) {
                VStack(alignment: .leading, spacing: 8) {
                    if let url { Link(url.absoluteString, destination: url).font(.callout) }
                    Text(text).font(.caption.monospaced()).textSelection(.enabled)
                }
                .padding(.vertical, 6)
            } label: {
                HStack(alignment: .firstTextBaseline) {
                    Text(name)
                    Spacer(minLength: 12)
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1).help(detail)
                }
                .contentShape(Rectangle())
                .onTapGesture { withAnimation { open.toggle() } }
            }
        }
    }
}
