import SwiftUI

/// The inside average over the chosen period as a row of bars, low enough
/// to leave the screen to the plan. A finger on it looks back in time; Play
/// runs through the period on the plan.
struct TouchTimeline: View {
    let timeline: Timeline
    let legend: Legend
    @Binding var idx: Int?
    @Binding var span: String
    @State private var playing: Task<Void, Never>?
    @Environment(\.colorScheme) private var scheme

    private var position: Int { min(idx ?? timeline.n - 1, timeline.n - 1) }
    private var now: Bool { position >= timeline.n - 1 }

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Button {
                playing == nil ? play() : stop()
            } label: {
                Image(systemName: playing == nil ? "play.fill" : "pause.fill")
                    .frame(width: 44, height: 44)
                    .background(Color(uiColor: .secondarySystemGroupedBackground), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(playing == nil ? "Play the period" : "Pause")
            VStack(spacing: 2) {
                GeometryReader { geo in
                    Canvas { c, size in draw(&c, size) }
                        .contentShape(Rectangle())
                        .gesture(DragGesture(minimumDistance: 0).onChanged { g in
                            stop()
                            select(Int((g.location.x / max(geo.size.width, 1) * Double(timeline.n)).rounded(.down)))
                        })
                }
                .frame(height: 44)
                .accessibilityElement()
                .accessibilityLabel("Time on the plan")
                .accessibilityValue(timeline.label(position))
                .accessibilityAdjustableAction { d in
                    stop()
                    select(position + (d == .increment ? 4 : -4))
                }
                HStack {
                    Menu {
                        Picker("Period", selection: $span) {
                            ForEach(periods, id: \.value) { Text($0.label).tag($0.value) }
                        }
                    } label: {
                        HStack(spacing: 3) {
                            Text(timeline.start(span))
                            Image(systemName: "chevron.up.chevron.down").imageScale(.small)
                        }
                        .frame(minHeight: 28)
                        .contentShape(Rectangle())
                    }
                    .tint(.secondary)
                    .accessibilityLabel("Period, from \(timeline.start(span))")
                    Spacer()
                    if now {
                        Text("Now").fontWeight(.semibold)
                    } else {
                        Button("\(timeline.label(position))  ·  Back to now") {
                            stop()
                            idx = nil
                        }
                        .fontWeight(.semibold)
                        .frame(minHeight: 28)
                    }
                }
                .font(.footnote)
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.8)
            }
        }
        .onDisappear { stop() }
    }

    private func draw(_ c: inout GraphicsContext, _ size: CGSize) {
        let n = max(timeline.n, 1)
        let w = size.width / Double(n)
        if let bounds = timeline.bounds {
            let range = max(bounds.upperBound - bounds.lowerBound, 0.5)
            for (i, v) in timeline.series.enumerated() {
                guard let v else { continue }
                let h = 8 + (v - bounds.lowerBound) / range * (size.height - 14)
                let bar = CGRect(x: Double(i) * w + w * 0.15, y: size.height - h, width: max(w * 0.7, 1), height: h)
                let color = scheme == .dark ? legend.color(v) : legend.color(v).deepened()
                c.fill(Path(roundedRect: bar, cornerRadius: min(w * 0.35, 2)), with: .color(color.opacity(i <= position ? 1 : 0.3)))
            }
        }
        let x = min(max((Double(position) + 0.5) * w, 1.5), size.width - 1.5)
        c.fill(Path(roundedRect: CGRect(x: x - 1.5, y: 0, width: 3, height: size.height), cornerRadius: 1.5), with: .color(.primary))
    }

    private func select(_ i: Int) {
        let i = min(max(i, 0), timeline.n - 1)
        let next = i >= timeline.n - 1 ? nil : i
        if next != idx { idx = next }
    }

    /// From the start of the period, or from the chosen moment, to now in
    /// about six seconds.
    private func play() {
        if now { idx = 0 }
        playing = Task {
            while !Task.isCancelled, !now {
                try? await Task.sleep(for: .seconds(6.0 / Double(max(timeline.n, 1))))
                if !Task.isCancelled { select(position + 1) }
            }
            if !Task.isCancelled { playing = nil }
        }
    }

    private func stop() {
        playing?.cancel()
        playing = nil
    }
}
