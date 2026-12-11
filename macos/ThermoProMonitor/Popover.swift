import SwiftUI

/// The panel under the menu bar icon: the summary. The details are in the
/// window.
struct Popover: View {
    @Environment(Store.self) private var store
    @Environment(\.openSettings) private var openSettings
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            header
            content
            Divider()
            footer
        }
        .padding(14)
        .frame(width: 360)
        // A little of the window color over the system material: the panel
        // stays translucent, but less of the desktop shows through.
        .background(Color(nsColor: .windowBackgroundColor).opacity(0.15))
    }

    @ViewBuilder private var content: some View {
        if let message = store.bluetooth {
            BluetoothNotice(text: message)
        } else if let error = store.error, store.live == nil {
            Notice(text: error, button: "Settings…") { showSettings() }
        } else if let scene = store.live {
            TilesView(tiles: scene.top)
            PlanView(scene: scene, width: 332, maxHeight: 280) { d in
                store.device = d
                showWindow()
            }
        } else {
            ProgressView(store.source == .local ? "Listening for thermometers…" : "Connecting…")
                .frame(maxWidth: .infinity, minHeight: 160)
        }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(store.live?.title ?? "ThermoPro Monitor").font(.headline)
            Spacer()
            if let status = store.live?.status {
                StatusBadge(text: status, live: true)
            }
        }
    }

    private var footer: some View {
        HStack {
            Button("Open Window") { showWindow() }
                .keyboardShortcut(.defaultAction)
            Spacer()
            Button {
                showSettings()
            } label: {
                Image(systemName: "gearshape")
            }
            .help("Settings")
            Button {
                NSApp.terminate(nil)
            } label: {
                Image(systemName: "power")
            }
            .help("Quit ThermoPro Monitor")
        }
        .buttonStyle(.borderless)
    }

    /// A menu bar app is not active, so its windows open behind the others:
    /// bring the app forward first.
    private func showSettings() {
        close()
        NSApp.activate()
        openSettings()
    }

    /// Closes this panel. `dismiss` does it for a menu bar extra window; the
    /// panel's own window is closed too, in case it did not.
    private func close() {
        dismiss()
        for w in NSApp.windows where String(describing: type(of: w)).contains("MenuBarExtra") {
            w.close()
        }
    }

    private func showWindow() {
        close()
        openWindow(id: MainWindow.id)
        NSApp.activate()
    }
}

struct StatusBadge: View {
    let text: String
    let live: Bool

    var body: some View {
        Label {
            Text(text)
        } icon: {
            if live {
                // The hidden symbol gives the size and the text baseline,
                // which an AppKit view does not have.
                Image(systemName: "dot.radiowaves.up.forward").hidden().overlay { LiveWaves() }
            } else {
                Image(systemName: "clock.arrow.circlepath")
            }
        }
        .font(.caption.weight(.medium))
        .foregroundStyle(live ? Palette.ok : .secondary)
    }
}

/// The radio waves of the Live badge, lighting up one after another. The
/// symbol's own repeating effect is drawn by the app on every frame, also
/// in the menu bar panel after it closes, for a third of a CPU core. Here
/// the app makes four pictures once, and the system fades between them.
struct LiveWaves: NSViewRepresentable {
    func makeNSView(context _: Context) -> WavesView { WavesView() }
    func updateNSView(_: WavesView, context _: Context) {}

    final class WavesView: NSView {
        private let waves = CALayer()

        private static func symbol(_ value: Double) -> NSImage? {
            NSImage(systemSymbolName: "dot.radiowaves.up.forward", variableValue: value, accessibilityDescription: nil)?
                .withSymbolConfiguration(.init(pointSize: NSFont.preferredFont(forTextStyle: .caption1).pointSize, weight: .medium)
                    .applying(.init(paletteColors: [.systemGreen])))
        }

        override init(frame: NSRect) {
            super.init(frame: frame)
            wantsLayer = true
            waves.contentsGravity = .resizeAspect
            layer?.addSublayer(waves)
            setAccessibilityHidden(true)
        }
        required init?(coder: NSCoder) { nil }

        override func hitTest(_: NSPoint) -> NSView? { nil }

        override func layout() {
            super.layout()
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            waves.frame = bounds
            CATransaction.commit()
        }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            draw()
        }
        override func viewDidChangeBackingProperties() {
            super.viewDidChangeBackingProperties()
            draw()
        }
        override func viewDidChangeEffectiveAppearance() {
            super.viewDidChangeEffectiveAppearance()
            draw()
        }

        /// The dot and the three waves, each lit alone with the rest dim. A
        /// variable symbol lights them up to a value, so what one step adds
        /// to the step before is one part.
        static func pictures(scale: CGFloat) -> [CGImage] {
            let space = CGColorSpace(name: CGColorSpace.sRGB)!
            var size = (w: 0, h: 0)
            let steps: [[UInt8]] = [0, 0.25, 0.5, 0.75, 1].compactMap { value in
                guard let image = symbol(value) else { return nil }
                size = (Int((image.size.width * scale).rounded(.up)), Int((image.size.height * scale).rounded(.up)))
                var px = [UInt8](repeating: 0, count: size.w * size.h * 4)
                px.withUnsafeMutableBytes { p in
                    guard let c = CGContext(data: p.baseAddress, width: size.w, height: size.h, bitsPerComponent: 8, bytesPerRow: size.w * 4,
                                            space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
                    c.scaleBy(x: scale, y: scale)
                    NSGraphicsContext.saveGraphicsState()
                    NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: false)
                    image.draw(in: NSRect(origin: .zero, size: image.size))
                    NSGraphicsContext.restoreGraphicsState()
                }
                return px
            }
            guard steps.count == 5 else { return [] }
            return (1...4).compactMap { k in
                var px = steps[0]
                for i in px.indices { px[i] = UInt8(clamping: Int(px[i]) + Int(steps[k][i]) - Int(steps[k - 1][i])) }
                guard let data = CGDataProvider(data: Data(px) as CFData) else { return nil }
                return CGImage(width: size.w, height: size.h, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: size.w * 4, space: space,
                               bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                               provider: data, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
            }
        }

        /// Makes the pictures for this screen and appearance, and starts
        /// over. Layers lose their animations when they leave a window.
        private func draw() {
            waves.removeAllAnimations()
            guard let window else { return }
            let scale = window.backingScaleFactor
            var pictures: [CGImage] = []
            effectiveAppearance.performAsCurrentDrawingAppearance { pictures = Self.pictures(scale: scale) }
            waves.contentsScale = scale
            waves.contents = Self.symbol(1)?.layerContents(forContentsScale: scale)
            guard pictures.count == 4, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
            let run = CAKeyframeAnimation(keyPath: "contents")
            // Each picture stands for a moment, then fades into the next.
            run.values = [0, 0, 1, 1, 2, 2, 3, 3, 0].map { pictures[$0] }
            run.keyTimes = [0, 0.1, 0.25, 0.35, 0.5, 0.6, 0.75, 0.85, 1]
            run.duration = 1.4
            run.repeatCount = .infinity
            // The menu bar panel closes and opens again with the same view.
            run.isRemovedOnCompletion = false
            // A slow fade needs no more frames than this.
            run.preferredFrameRateRange = CAFrameRateRange(minimum: 8, maximum: 20, preferred: 15)
            waves.add(run, forKey: "waves")
        }
    }
}

struct BluetoothNotice: View {
    @Environment(Store.self) private var store
    let text: String

    var body: some View {
        Notice(text: text, button: store.bluetoothAsk ? "Allow Bluetooth…" : store.bluetoothDenied ? "Open System Settings" : nil) {
            if store.bluetoothAsk { store.allowBluetooth() } else { BluetoothAccess.openSettings() }
        }
    }
}

struct Notice: View {
    let text: String
    let button: String?
    let action: () -> Void

    var body: some View {
        ContentUnavailableView {
            Label("No readings", systemImage: "sensor")
        } description: {
            Text(text)
        } actions: {
            if let button {
                Button(button, action: action)
            }
        }
        .frame(minHeight: 180)
    }
}

/// The tiles above the plan (topItems on the page).
struct TilesView: View {
    let tiles: [Tile]
    var columns = 2

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: columns), spacing: 8) {
            ForEach(tiles) { TileView(tile: $0) }
        }
    }
}

struct TileView: View {
    let tile: Tile

    var body: some View {
        let style = tileStyle(tile.icon)
        HStack(spacing: 10) {
            Image(systemName: style.symbol)
                .symbolRenderingMode(.hierarchical)
                .font(.system(size: 16, weight: .semibold))
                .foregroundStyle(.white)
                .frame(width: 32, height: 32)
                .background(style.color.gradient, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            VStack(alignment: .leading, spacing: 0) {
                Text(tile.value)
                    .font(.system(size: 18, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .contentTransition(.numericText())
                Text(tile.label).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .padding(8)
        .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .animation(.snappy, value: tile.value)
        .accessibilityElement(children: .combine)
    }
}

struct LegendView: View {
    let legend: Legend

    var body: some View {
        HStack(spacing: 8) {
            Text(legend.min).font(.caption).foregroundStyle(.secondary).monospacedDigit()
            LinearGradient(stops: legend.stops.map { .init(color: Color(hex: $0.color), location: $0.at / 100) },
                           startPoint: .leading, endPoint: .trailing)
                .frame(height: 6)
                .clipShape(Capsule())
            Text(legend.max).font(.caption).foregroundStyle(.secondary).monospacedDigit()
        }
        .accessibilityHidden(true)
    }
}

extension Legend {
    /// The color of a value on this scale, as the page colors the timeline.
    func color(_ v: Double) -> Color {
        let c = rgb(v)
        return Color(.sRGB, red: c.0, green: c.1, blue: c.2)
    }

    /// The same color as red, green and blue from 0 to 1.
    func rgb(_ v: Double) -> (Double, Double, Double) {
        func number(_ s: String) -> Double { Double(s.filter { "-0123456789.".contains($0) }) ?? 0 }
        let lo = number(min), hi = number(max)
        let pos = (v - lo) / Swift.max(hi - lo, 0.0001) * 100
        guard let first = stops.first, let last = stops.last else { return (0.5, 0.5, 0.5) }
        if pos <= first.at { return hex(first.color) }
        for (a, b) in zip(stops, stops.dropFirst()) where pos <= b.at {
            let k = (pos - a.at) / Swift.max(b.at - a.at, 0.0001)
            let (ca, cb) = (hex(a.color), hex(b.color))
            return (ca.0 + (cb.0 - ca.0) * k, ca.1 + (cb.1 - ca.1) * k, ca.2 + (cb.2 - ca.2) * k)
        }
        return hex(last.color)
    }

    private func hex(_ hex: String) -> (Double, Double, Double) {
        let v = UInt64(hex.dropFirst(), radix: 16) ?? 0
        return (Double((v >> 16) & 0xff) / 255, Double((v >> 8) & 0xff) / 255, Double(v & 0xff) / 255)
    }
}
