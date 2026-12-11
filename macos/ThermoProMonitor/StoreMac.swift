import AppKit
import SwiftUI
import WebKit

// What only the Mac app does with the store: a new start after a reset, and
// pictures of itself without a screen.

extension Appearance {
    var appearance: NSAppearance? {
        switch self {
        case .system: nil
        case .light: NSAppearance(named: .aqua)
        case .dark: NSAppearance(named: .darkAqua)
        }
    }
}

extension Store {
    /// Forgets the settings, the plan, the names and the sign-in, and the
    /// recorded history too if asked, and starts the app again as new. The
    /// new start does the deleting (`finishReset`), when this one no longer
    /// has the files open.
    func reset(history: Bool) {
        WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {
            MainActor.assumeIsolated {
                UserDefaults.standard.set(history ? "all" : "settings", forKey: "reset")
                UserDefaults.standard.set(Int(ProcessInfo.processInfo.processIdentifier), forKey: "resetAfter")
                let how = NSWorkspace.OpenConfiguration()
                how.createsNewApplicationInstance = true
                NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: how) { _, error in
                    let failed = error?.localizedDescription
                    DispatchQueue.main.async {
                        // Without a new instance the reset waits for the
                        // next start.
                        if let failed { self.error = "Open the app again to finish the reset: \(failed)" } else { NSApp.terminate(nil) }
                    }
                }
            }
        }
    }

    /// The second half of `reset`, before anything is read. True after one.
    static func finishReset() -> Bool {
        let defaults = UserDefaults.standard
        guard let what = defaults.string(forKey: "reset") else { return false }
        // Wait until the old instance has closed the database, 10 s at most.
        let old = pid_t(defaults.integer(forKey: "resetAfter"))
        for _ in 0..<100 where old > 0 && old != getpid() {
            if kill(old, 0) != 0, errno == ESRCH { break }
            usleep(100_000)
        }
        deleteFiles(history: what == "all")
        return true
    }

    /// For a look at the window without a screen: `-snapshot <name.png>`
    /// (and `-snapshotDark YES`) renders the window's content into a
    /// picture once its scene is ready, then quits.
    /// `-snapshotLive YES`: the plan in a real window off the screen,
    /// taken from its layers as the screen would show them, so AppKit views
    /// such as the airflow are in it (ImageRenderer leaves them out).
    private func liveSnapshot(_ scene: PlanScene, to path: String, dark: Bool) {
        let host = NSHostingView(rootView: PlanView(scene: scene, width: 900, maxHeight: 640, device: device) { _ in }
            .padding(20)
            .environment(\.colorScheme, dark ? .dark : .light)
            .background(Color(nsColor: dark ? NSColor(white: 0.12, alpha: 1) : .white)))
        let size = host.fittingSize
        let window = NSWindow(contentRect: NSRect(x: -20000, y: -20000, width: size.width, height: size.height),
                              styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = host
        window.orderFrontRegardless()
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
            guard let layer = host.layer, let rep = NSBitmapImageRep(
                bitmapDataPlanes: nil, pixelsWide: Int(size.width * 2), pixelsHigh: Int(size.height * 2),
                bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
                let ctx = NSGraphicsContext(bitmapImageRep: rep)
            else { return NSApp.terminate(nil) }
            ctx.cgContext.scaleBy(x: 2, y: 2)
            // Core Animation draws upside down into a bitmap context.
            ctx.cgContext.translateBy(x: 0, y: size.height)
            ctx.cgContext.scaleBy(x: 1, y: -1)
            layer.presentation()?.render(in: ctx.cgContext) ?? layer.render(in: ctx.cgContext)
            if let png = rep.representation(using: .png, properties: [:]) {
                try? png.write(to: FileManager.default.temporaryDirectory.appendingPathComponent((path as NSString).lastPathComponent))
            }
            NSApp.terminate(nil)
        }
    }

    func snapshot(_ scene: PlanScene, to path: String, tries: Int = 0) {
        // An air conditioner's panel needs the units, which come apart.
        if case .ac = device, acs == nil, tries < 20 {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { self.snapshot(scene, to: path, tries: tries + 1) }
            return
        }
        if Screenshots.kind != nil {
            return Screenshots.show(self)
        }
        if chart.sensor != nil, !chart.loaded, tries < 20 {
            Task {
                await chart.load()
                snapshot(scene, to: path, tries: tries + 1)
            }
            return
        }
        let dark = UserDefaults.standard.bool(forKey: "snapshotDark")
        if UserDefaults.standard.bool(forKey: "snapshotLive") {
            return liveSnapshot(scene, to: path, dark: dark)
        }
        // ImageRenderer draws no scroll views: the plan and the timeline
        // are rendered on their own.
        let view = VStack(spacing: 14) {
            VStack(spacing: 12) {
                PlanView(scene: scene, width: 900, maxHeight: 640, device: device) { _ in }
                LegendView(legend: scene.legend)
            }
            .graphite()
            if let tl = scene.timeline {
                TimelineView(timeline: tl, legend: scene.legend, idx: .constant(nil), span: .constant(span)).graphite()
            }
        }
        .padding(20)
        .frame(width: 980)
        let shot = HStack(alignment: .top, spacing: 0) {
            view
            if case .ac(let name) = device, let ac = scene.airConditioners.first(where: { $0.name == name }) {
                AcPanel(ac: ac, scene: scene, scrolls: false).frame(width: 400)
            } else if chart.sensor != nil {
                HistoryChart(model: chart, range: .constant(range), mouse: false).environment(self).padding(20).frame(width: 400)
            }
        }
        .environment(self)
        .environment(\.colorScheme, dark ? .dark : .light)
        .background(Color(nsColor: dark ? NSColor(white: 0.12, alpha: 1) : .white))
        let r = ImageRenderer(content: shot
            .environment(\.colorScheme, dark ? .dark : .light)
            .background(Color(nsColor: dark ? NSColor(white: 0.12, alpha: 1) : .white)))
        r.scale = 2
        if let img = r.nsImage, let tiff = img.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff),
           let png = rep.representation(using: .png, properties: [:]) {
            // The app is sandboxed: the picture goes to its own temporary
            // folder, under the name given.
            try? png.write(to: FileManager.default.temporaryDirectory.appendingPathComponent((path as NSString).lastPathComponent))
        }
        NSApp.terminate(nil)
    }
}
