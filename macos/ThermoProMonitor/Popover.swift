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
            Notice(text: message, button: store.bluetoothDenied ? "Open System Settings" : nil) {
                BluetoothAccess.openSettings()
            }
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
        Label(text, systemImage: live ? "dot.radiowaves.up.forward" : "clock.arrow.circlepath")
            .font(.caption.weight(.medium))
            .foregroundStyle(live ? Palette.ok : .secondary)
            // No repeating symbol effect here: SwiftUI draws it in the app
            // on every frame, and the menu bar panel keeps doing so after it
            // closes, for a third of a CPU core.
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
