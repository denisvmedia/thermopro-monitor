import SwiftUI

// The widgets' contents. The app has them too, for the screenshots.

/// When a reading was heard. It is a time, never "now": a widget shows
/// what the app last left for it.
struct HeardAt: View {
    let heard: Date?
    let now: Date

    /// Older than this, the reading says little about now.
    nonisolated static let old: TimeInterval = 30 * 60

    static func isOld(_ heard: Date?, _ now: Date) -> Bool { heard.map { now.timeIntervalSince($0) > old } ?? true }

    static func text(_ heard: Date?, _ now: Date) -> String {
        guard let heard else { return "Not heard yet" }
        if Calendar.current.isDate(heard, inSameDayAs: now) { return heard.formatted(date: .omitted, time: .shortened) }
        return heard.formatted(.dateTime.day().month(.abbreviated).hour().minute())
    }

    var body: some View {
        HStack(spacing: 3) {
            if Self.isOld(heard, now) { Image(systemName: "clock.badge.exclamationmark").accessibilityLabel("Old reading") }
            Text(Self.text(heard, now)).monospacedDigit()
        }
        .lineLimit(1).minimumScaleFactor(0.8)
    }
}

/// Before the app has heard anything.
struct NothingYet: View {
    static let locked = "Widgets are a part of the full version of HeatPlan."
    var text = "Open HeatPlan to hear your thermometers."

    var body: some View {
        VStack(spacing: 6) {
            Image(systemName: "thermometer.medium").font(.title2)
            Text(text).font(.caption).multilineTextAlignment(.center).minimumScaleFactor(0.8)
        }
        .foregroundStyle(.secondary)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// Small: one thermometer.
struct RoomContent: View {
    let state: WidgetState?
    let sensor: String?
    let now: Date
    var locked = false

    var body: some View {
        if locked {
            NothingYet(text: NothingYet.locked)
        } else if let state, let v = state.value(sensor) {
            let old = HeardAt.isOld(v.heard, now)
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 6) {
                    if let dot = v.dot {
                        Circle().fill(Color(css: dot)).frame(width: 10, height: 10)
                    } else {
                        Image(systemName: "house.fill").foregroundStyle(.orange)
                    }
                    Text(v.name).fontWeight(.semibold).lineLimit(1).minimumScaleFactor(0.7)
                }
                .font(.subheadline)
                Spacer(minLength: 4)
                Text(v.temperature)
                    .font(.system(size: 42, weight: .semibold, design: .rounded)).monospacedDigit()
                    .lineLimit(1).minimumScaleFactor(0.6)
                    .foregroundStyle(old ? .secondary : .primary)
                Label(v.humidity, systemImage: "humidity.fill")
                    .font(.subheadline.weight(.medium)).monospacedDigit()
                    .foregroundStyle(old ? AnyShapeStyle(.secondary) : AnyShapeStyle(Color.teal))
                Spacer(minLength: 4)
                HeardAt(heard: v.heard, now: now).font(.caption).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
        } else if state != nil, sensor != nil {
            NothingYet(text: "This thermometer is gone. Choose another: touch and hold the widget.")
        } else {
            NothingYet()
        }
    }
}

/// Medium: the plan with its values.
struct PlanContent: View {
    let state: WidgetState?
    let now: Date
    var locked = false

    var body: some View {
        if locked {
            NothingYet(text: NothingYet.locked)
        } else if let state {
            GeometryReader { geo in
                let vb = state.scene.viewBox
                let width = min(geo.size.height * vb[2] / max(vb[3], 1), geo.size.width * 0.66)
                HStack(spacing: 14) {
                    PlanView(scene: state.scene, width: width, maxHeight: geo.size.height, pins: 0.72...1.1, named: false) { _ in }
                        .opacity(HeardAt.isOld(state.heard, now) ? 0.6 : 1)
                    VStack(alignment: .leading, spacing: 0) {
                        value("Inside", "house.fill", .orange, state.inside)
                        if let outside = state.outside {
                            Spacer(minLength: 4)
                            value("Outside", "cloud.sun.fill", .blue, outside)
                        }
                        Spacer(minLength: 4)
                        HeardAt(heard: state.heard, now: now).font(.caption).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(width: geo.size.width, height: geo.size.height)
            }
        } else {
            NothingYet()
        }
    }

    private func value(_ name: String, _ symbol: String, _ color: Color, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Label { Text(name) } icon: { Image(systemName: symbol).foregroundStyle(color) }
                .font(.caption).foregroundStyle(.secondary)
            Text(text).font(.title2.weight(.semibold)).monospacedDigit()
                .foregroundStyle(HeardAt.isOld(state?.heard, now) ? .secondary : .primary)
        }
        .lineLimit(1).minimumScaleFactor(0.7)
        .accessibilityElement(children: .combine)
    }
}

/// The lock screen: inside and outside.
struct LockContent: View {
    enum Shape { case circle, rectangle, line }
    let state: WidgetState?
    let now: Date
    let shape: Shape
    var locked = false

    var body: some View {
        switch shape {
        case .line:
            if let state {
                Label(values(state) + (HeardAt.isOld(state.heard, now) ? ", \(HeardAt.text(state.heard, now))" : ""), systemImage: "house")
            } else {
                Label("Open HeatPlan", systemImage: "thermometer.medium")
            }
        case .circle:
            VStack(spacing: 0) {
                Image(systemName: state.map { HeardAt.isOld($0.heard, now) } ?? true ? "clock.badge.exclamationmark" : "house.fill").font(.caption2)
                Text(state?.inside ?? "–").font(.system(.body, design: .rounded).weight(.semibold)).monospacedDigit()
                if let outside = state?.outside { Text(outside).font(.caption2).monospacedDigit() }
            }
            .lineLimit(1).minimumScaleFactor(0.6)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(state.map { "\(values($0)), \(HeardAt.text($0.heard, now))" } ?? "Open HeatPlan")
        case .rectangle:
            if let state {
                VStack(alignment: .leading, spacing: 1) {
                    row("house.fill", "Inside", state.inside)
                    if let outside = state.outside { row("cloud.sun.fill", "Outside", outside) }
                    HeardAt(heard: state.heard, now: now).font(.caption2).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                Text(locked ? NothingYet.locked : "Open HeatPlan to hear your thermometers.").font(.caption)
            }
        }
    }

    private func values(_ s: WidgetState) -> String { s.inside + (s.outside.map { ", outside \($0)" } ?? "") }

    private func row(_ symbol: String, _ name: String, _ value: String) -> some View {
        HStack(spacing: 4) {
            Image(systemName: symbol).frame(width: 18)
            Text(name)
            Spacer(minLength: 2)
            Text(value).fontWeight(.semibold).monospacedDigit()
        }
        .font(.subheadline).lineLimit(1).minimumScaleFactor(0.7)
        .accessibilityElement(children: .combine)
    }
}

/// A tap on a widget opens the app, on the thermometer if it shows one:
/// heatplan://thermometer/A1B2
enum WidgetLink {
    static func url(_ sensor: String?) -> URL? {
        var c = URLComponents()
        (c.scheme, c.host, c.path) = ("heatplan", sensor == nil ? "plan" : "thermometer", sensor.map { "/" + $0 } ?? "")
        return c.url
    }

    static func sensor(_ url: URL) -> String? {
        url.scheme == "heatplan" && url.host() == "thermometer" ? url.pathComponents.last.flatMap { $0 == "/" ? nil : $0 } : nil
    }
}
