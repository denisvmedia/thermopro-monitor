import CoreGraphics
import Foundation
import Observation

/// A sensor's history as the core prepares it for a chart
/// (`view::ChartData`): one value per slot, or nil where nothing was heard.
struct HistoryData: Decodable, Sendable {
    let n: Int
    /// The span the slots cover, in Unix seconds.
    let from: Double
    let to: Double
    private(set) var temperature: [Double?]
    let humidity: [Double?]
    /// Water in air as the relative humidity it would give at the average
    /// temperature, to share the humidity scale, and in g/m³.
    let water: [Double?]
    let grams: [Double?]
    /// The same series smoothed, to draw the lines.
    private(set) var temperatureLine: [Double?]
    let humidityLine: [Double?]
    let waterLine: [Double?]
    /// The extremes of the temperature in each slot.
    private(set) var low: [Double?]
    private(set) var high: [Double?]

    /// Carbon dioxide in ppm, from an air monitor.
    struct CO2: Decodable, Sendable {
        let values: [Double?]
        /// The same joined between two readings, to draw the line.
        let line: [Double?]
    }
    private(set) var co2: CO2? = nil
    var ppm: [Double?] { co2?.values ?? Array(repeating: nil, count: n) }
    var ppmLine: [Double?] { co2?.line ?? Array(repeating: nil, count: n) }

    /// The temperatures on the person's scale.
    func onScale() -> HistoryData {
        var d = self
        for k in [\Self.temperature, \.temperatureLine, \.low, \.high] { d[keyPath: k] = d[keyPath: k].map { $0.map(Degrees.value) } }
        return d
    }

    /// The time of slot `i`.
    func time(_ i: Int) -> Double { from + (to - from) * Double(i) / Double(max(1, n - 1)) }

    /// The slots on screen, and one more on each side so that a line
    /// reaches the edge. Nil when the span is outside the data.
    func slots(_ s: TimeSpan) -> ClosedRange<Int>? {
        let k = Double(max(1, n - 1)) / max(1, to - from)
        let a = max(0, floor((s.from - from) * k)), b = min(Double(n - 1), ceil((s.to - from) * k))
        return a <= b ? Int(a)...Int(b) : nil
    }

    /// The slot with a reading nearest to a time.
    func nearest(_ t: Double) -> Int? {
        let i = Int(((t - from) / max(1, to - from) * Double(n - 1)).rounded())
        for d in 0...(n + abs(i)) {
            if temperature.indices.contains(i - d), temperature[i - d] != nil { return i - d }
            if temperature.indices.contains(i + d), temperature[i + d] != nil { return i + d }
        }
        return nil
    }
}

/// A part of time, in Unix seconds.
struct TimeSpan: Equatable, Sendable {
    var from: Double
    var to: Double
    var length: Double { to - from }
}

struct HistoryRecovery: Decodable, Sendable {
    let phase: String
    let gaps: Int
    let manual: Bool
    let canSync: Bool
    let lastResult: String?
    let retryAt: Date?

    var message: String {
        let count = "\(gaps) \(gaps == 1 ? "gap" : "gaps") in view."
        let status: String
        switch phase {
        case "no_gaps": return "No gaps to sync in this view."
        case "disabled": return "\(count) History sync is off for this source."
        case "unsupported": return "\(count) This thermometer doesn’t provide stored history."
        case "reading": return "\(count) Syncing history from the thermometer…"
        case "saving": return "\(count) Saving the recovered history…"
        case "offline": status = "\(count) Waiting for a signal from the thermometer."
        case "backoff":
            status = retryAt.map { "\(count) Next retry after \($0.formatted(date: .omitted, time: .shortened))." }
                ?? "\(count) Waiting to retry."
        default: status = "\(count) Waiting for a safe time to read."
        }
        let result: String
        switch lastResult {
        case "failed": result = " The last read failed."
        case "expired": result = " The last attempt timed out."
        case "deferred": result = " The last read was deferred to keep live readings running."
        case "short": result = " The thermometer returned a shorter history than requested."
        case "empty": result = " The thermometer had no records for the last requested gap."
        case "partial": result = " The last read filled some gaps."
        default: result = ""
        }
        return status + result
    }
}

struct ViewedHistory: Decodable, Sendable {
    let chart: HistoryData?
    let recovery: HistoryRecovery?
}

struct ChartViewRequest: Sendable {
    let id: String
    let revision: UInt64
    let visible: TimeSpan
}

enum ChartSeries: CaseIterable { case temperature, humidity, water, co2 }

/// What a room's chart shows and what the mouse does to it, as the page's
/// chart (`wireChart` in web/index.html): drag to zoom into a span, scroll
/// to see more or less around the pointer, scroll sideways or drag with the
/// middle button to move in time, double-click to step back. The panel's
/// chart and the large chart share it, as they share the zoom on the page.
@MainActor @Observable final class ChartModel {
    /// The shortest span to zoom into, in seconds.
    static let shortest = 600.0

    typealias Fetch = @MainActor (_ sensor: String, _ span: TimeSpan, _ points: Int) async throws -> HistoryData?
    typealias ViewedFetch = @MainActor (String, TimeSpan, Int, ChartViewRequest) async throws -> ViewedHistory
    typealias Retry = @MainActor (String, String, UInt64) async throws -> Bool

    private struct Zoom: Equatable {
        var span: TimeSpan
        /// Made by scrolling: the next scroll replaces it, so that one
        /// double-click takes all of it back.
        var scrolled: Bool
    }

    /// The time on screen.
    private(set) var view = TimeSpan(from: 0, to: 1)
    /// The span the scales are fitted to: they stay while the view glides.
    private(set) var fitted = TimeSpan(from: 0, to: 1)
    private(set) var data: HistoryData?
    private(set) var sensor: String?
    /// Whether an answer came for this sensor, if only an empty one.
    private(set) var loaded = false
    var hidden: Set<ChartSeries> = []
    private(set) var recovery: HistoryRecovery?
    private(set) var syncMessage: String?
    private(set) var syncing = false
    var canSync: Bool { recovery?.canSync == true && recoverySpan == view && !syncing && !loading }
    /// The pointer over the plot, as a part of its width.
    private(set) var pointer: Double?
    /// The span being dragged over, in parts of the width.
    private(set) var selection: ClosedRange<Double>?
    private(set) var panning = false

    private var zooms: [Zoom] = []
    var zoomed: Bool { !zooms.isEmpty }
    /// Changes with every zoom step.
    var zoomedSpan: TimeSpan? { zooms.last?.span }

    /// The chosen range: seconds, or "all".
    private(set) var range: String

    @ObservationIgnored var fetch: Fetch?
    @ObservationIgnored var fetchViewed: ViewedFetch?
    @ObservationIgnored var retry: Retry?
    @ObservationIgnored var closeView: ((String, UInt64) -> Void)?
    @ObservationIgnored private let recoveryViewID = UUID().uuidString
    @ObservationIgnored private var recoveryOwner: Bool?
    @ObservationIgnored private var revision: UInt64 = 0
    private var recoverySpan: TimeSpan?
    @ObservationIgnored private var syncAttempt = 0
    @ObservationIgnored private let clock: () -> Double
    @ObservationIgnored private var target: TimeSpan?
    @ObservationIgnored private var gliding: Task<Void, Never>?
    @ObservationIgnored private var settle: Task<Void, Never>?
    @ObservationIgnored private var have: TimeSpan?
    /// The sensor's first reading, once an answer started later than asked.
    @ObservationIgnored private var first: Double?
    @ObservationIgnored private var request = 0
    private var loading = false
    @ObservationIgnored private var dragFrom: Double?
    @ObservationIgnored private var panFrom: (x: Double, view: TimeSpan)?
    /// How many charts are on screen: without one, nothing is loaded.
    @ObservationIgnored private var small = 0
    @ObservationIgnored private var big = 0

    init(range: String, clock: @escaping () -> Double = { Date().timeIntervalSince1970 }) {
        self.range = range
        self.clock = clock
    }

    private var now: Double { clock().rounded(.down) + 1 }

    /// The zoomed span, or the chosen range up to now. "All" starts at the
    /// first reading once that is known.
    private var resting: TimeSpan {
        if let z = zooms.last { return z.span }
        guard let s = Double(range) else { return TimeSpan(from: first ?? 0, to: now) }
        return TimeSpan(from: now - s, to: now)
    }

    // MARK: Loading

    func appeared(big isBig: Bool) {
        if isBig { big += 1 } else { small += 1 }
        Task { await load() }
    }

    func disappeared(big isBig: Bool) {
        if isBig { big -= 1 } else { small -= 1 }
    }

    func reportHistoryView(_ active: Bool, big isBig: Bool) {
        if active {
            guard recoveryOwner != isBig else { return }
            recoveryOwner = isBig
            refresh()
        } else if recoveryOwner == isBig {
            recoveryOwner = nil
            withdrawHistoryView()
        }
    }

    private func withdrawHistoryView() {
        if revision != 0 {
            revision += 1
            closeView?(recoveryViewID, revision)
        }
        syncAttempt += 1
        recovery = nil
        recoverySpan = nil
        syncMessage = nil
        syncing = false
    }

    /// The sensor of the chosen room. Another one starts empty, with the
    /// same span.
    func show(_ id: String?) {
        guard id != sensor else { return }
        clear()
        sensor = id
        view = resting
        fitted = view
        refresh()
    }

    /// Another source: nothing of the old one stays.
    func clear() {
        withdrawHistoryView()
        request += 1
        loading = false
        sensor = nil
        data = nil
        have = nil
        first = nil
        loaded = false
        stopGlide()
        settle?.cancel()
    }

    /// New readings may have come.
    func refresh() {
        if small + big > 0 { Task { await load() } }
    }

    func refreshRecovery() {
        if recoveryOwner != nil, recovery?.manual == true, !loading, !syncing { refresh() }
    }

    func syncHistory() {
        guard canSync, recoveryOwner != nil, let sensor, let retry else { return }
        let acceptedRevision = revision
        let acceptedSpan = view
        syncAttempt += 1
        let attempt = syncAttempt
        syncing = true
        syncMessage = "Requesting history sync…"
        Task {
            guard attempt == syncAttempt else { return }
            let message: String
            do {
                let accepted = try await retry(sensor, recoveryViewID, acceptedRevision)
                message = accepted ? "Sync requested. Waiting for a safe time to read."
                    : "Sync is already queued or the chart has changed."
            } catch {
                message = "Couldn’t request history sync. Try again."
            }
            guard attempt == syncAttempt else { return }
            syncing = false
            syncMessage = view == acceptedSpan ? message : nil
            await load(keepingSyncMessage: true)
        }
    }

    /// Loads the span with one more on each side of it, so the view can
    /// widen and move at once. A newer load wins over one on its way.
    func load(keepingSyncMessage: Bool = false) async {
        guard !syncing, let sensor, let fetch else { return }
        let s = target ?? (panning ? view : resting)
        let want = TimeSpan(from: max(0, s.from - s.length), to: min(now, s.to + s.length))
        request += 1
        let mine = request
        loading = true
        let answer: HistoryData??
        let points = big > 0 ? 2000 : 900
        var viewed: ViewedHistory?
        var trackedRevision: UInt64?
        do {
            if recoveryOwner != nil, let fetchViewed {
                revision += 1
                trackedRevision = revision
                let tracking = ChartViewRequest(id: recoveryViewID, revision: revision, visible: s)
                let response = try await fetchViewed(sensor, want, points, tracking)
                viewed = response
                answer = .some(response.chart)
            } else {
                answer = .some(try await fetch(sensor, want, points))
            }
        } catch { answer = nil }
        guard mine == request else { return }
        loading = false
        // A failed load keeps what was there.
        if let answer {
            data = answer
            have = want
            loaded = true
            if let d = answer, d.from > want.from { first = d.from }
        }
        if target == nil, !panning { view = resting }
        fitted = target ?? view
        if trackedRevision == revision, let viewed {
            recovery = viewed.recovery
            recoverySpan = view == s || (!panning && target == nil && !zoomed) ? view : nil
            if !syncing && (!keepingSyncMessage || !["waiting", "offline", "backoff"].contains(recovery?.phase ?? "")) {
                syncMessage = nil
            }
        } else if trackedRevision == revision {
            recoverySpan = nil
        }
    }

    /// Loads when the view ran past the data, else after a pause.
    private func follow(_ s: TimeSpan) {
        settle?.cancel()
        if let have, s.from < have.from || s.to > have.to + 60, !loading { Task { await load() } }
        settle = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(220))
            if !Task.isCancelled { await self?.load() }
        }
    }

    // MARK: Ranges

    func choose(range r: String) {
        range = r
        stepOut(all: true)
    }

    func resetZoom() { stepOut(all: true) }

    /// Back to the span before the last zoom.
    func stepBack() { if zoomed { stepOut(all: false) } }

    private func stepOut(all: Bool) {
        stopGlide()
        settle?.cancel()
        if all { zooms = [] } else { _ = zooms.popLast() }
        arrive()
    }

    func zoom(to s: TimeSpan) {
        guard s.length > 0 else { return }
        stopGlide()
        settle?.cancel()
        zooms.append(Zoom(span: TimeSpan(from: s.from.rounded(.down), to: s.to.rounded(.up)), scrolled: false))
        arrive()
    }

    /// Shows the resting span from what is loaded while finer steps come.
    private func arrive() {
        view = resting
        fitted = view
        Task { await load() }
    }

    private func keep(_ s: TimeSpan) {
        let z = Zoom(span: TimeSpan(from: s.from.rounded(.down), to: s.to.rounded(.up)), scrolled: true)
        if zooms.last?.scrolled == true { zooms[zooms.count - 1] = z } else { zooms.append(z) }
    }

    /// Keeps a span between the epoch and now, at its length.
    private func inside(_ s: TimeSpan) -> TimeSpan {
        let w = min(s.length, now)
        let from = max(0, min(s.from, now - w))
        return TimeSpan(from: from, to: from + w)
    }

    // MARK: The mouse. Positions are parts of the plot's width, 0 to 1.

    func hover(_ x: Double?) { pointer = x }

    /// The slot under the pointer, for both plots at once. None while the
    /// view moves or a span is being dragged.
    var hovered: Int? {
        guard let pointer, let data, selection == nil, !panning, target == nil,
              let k = data.nearest(view.from + view.length * pointer) else { return nil }
        let t = data.time(k)
        return t >= view.from && t <= view.to ? k : nil
    }

    func dragBegan(_ x: Double) { dragFrom = x }

    func dragged(_ x: Double) {
        guard let dragFrom else { return }
        selection = min(dragFrom, x)...max(dragFrom, x)
    }

    /// `width` is the plot's, in points: less than 6 of them is a click.
    func dragEnded(_ x: Double, width: Double) {
        guard let d = dragFrom else { return }
        dragFrom = nil
        selection = nil
        pointer = x
        let a = min(d, x), b = max(d, x)
        guard (b - a) * width >= 6, view.length * (b - a) >= Self.shortest else { return }
        zoom(to: TimeSpan(from: view.from + view.length * a, to: view.from + view.length * b))
    }

    func panBegan(_ x: Double) {
        stopGlide()
        settle?.cancel()
        panFrom = (x, view)
        panning = true
    }

    /// Follows the pointer one to one.
    func panned(_ x: Double) {
        guard let (x0, s) = panFrom else { return }
        let d = (x - x0) * s.length
        view = inside(TimeSpan(from: s.from - d, to: s.to - d))
        if let have, view.from < have.from || view.to > have.to + 60, !loading { Task { await load() } }
    }

    /// Two fingers: `scale` is how far they spread since they touched, at
    /// the place `a` then and `b` now. The time under them stays there, so
    /// they zoom and move in time at once. Starts with `panBegan` and ends
    /// with `panEnded`.
    func pinched(scale: Double, from a: Double, to b: Double) {
        guard let (_, s) = panFrom, scale > 0 else { return }
        let w = min(max(s.length / scale, Self.shortest), now)
        let t = s.from + s.length * a
        view = inside(TimeSpan(from: t - w * b, to: t - w * b + w))
        if let have, view.from < have.from || view.to > have.to + 60, !loading { Task { await load() } }
    }

    func panEnded() {
        guard let (_, s) = panFrom else { return }
        panFrom = nil
        panning = false
        guard view != s else { return }
        keep(view)
        fitted = view
        Task { await load() }
    }

    /// The wheel, in points as a page gets them: down (`dy` > 0) shows more
    /// time around the pointer, up shows less, and sideways moves in time.
    func scrolled(dx: Double, dy: Double, at x: Double, width: Double) {
        guard !panning, dragFrom == nil, dx != 0 || dy != 0, width > 0 else { return }
        let s = target ?? view
        let next: TimeSpan
        if abs(dx) > abs(dy) {
            let d = dx / width * s.length
            next = TimeSpan(from: s.from + d, to: s.to + d)
        } else {
            let w = min(max(s.length * exp(dy * 0.002), Self.shortest), now)
            let at = s.from + s.length * x
            next = TimeSpan(from: at - w * x, to: at - w * x + w)
        }
        let t = inside(next)
        target = t
        keep(t)
        glide()
        follow(t)
    }

    /// The view moves part of the way to its target every frame. When it
    /// arrives, the scales fit the new span.
    private func glide() {
        guard gliding == nil else { return }
        gliding = Task { [weak self] in
            while !Task.isCancelled, let self, self.glideStep() {
                try? await Task.sleep(for: .milliseconds(16))
            }
        }
    }

    private func glideStep() -> Bool {
        guard let t = target else { gliding = nil; return false }
        view.from += (t.from - view.from) * 0.32
        view.to += (t.to - view.to) * 0.32
        if abs(t.from - view.from) + abs(t.to - view.to) < t.length / 3000 {
            view = t
            fitted = t
            target = nil
            gliding = nil
            return false
        }
        return true
    }

    private func stopGlide() {
        gliding?.cancel()
        gliding = nil
        target = nil
    }

    // MARK: Numbers for the axes

    /// The lowest and the highest value on the fitted span of the series a
    /// plot draws, the raw ones and the lines.
    func extent(_ series: KeyPath<HistoryData, [Double?]>...) -> ClosedRange<Double>? {
        guard let data, let r = data.slots(fitted) else { return nil }
        let v = series.flatMap { data[keyPath: $0][r].compactMap { $0 } }
        guard let a = v.min(), let b = v.max() else { return nil }
        return a...b
    }

    /// Round values inside a scale, about `count` of them.
    static func ticks(_ r: ClosedRange<Double>, count: Int) -> [Double] {
        let raw = (r.upperBound - r.lowerBound) / Double(max(1, count))
        guard raw > 0, raw.isFinite else { return [] }
        let p = pow(10, floor(log10(raw)))
        let step = ([1, 2, 5, 10].first { $0 * p >= raw * 0.999 } ?? 10) * p
        let a = Int(ceil(r.lowerBound / step)), b = Int(floor(r.upperBound / step))
        return a <= b ? (a...b).map { Double($0) * step } : []
    }

    /// Round local times on the view, at most about `count` of them. They
    /// are tied to the clock, so they move with the line.
    static func times(_ s: TimeSpan, count: Int, zone: TimeZone = .current) -> (step: Double, at: [Double]) {
        let m = 60.0, h = 3600.0, d = 86_400.0
        let steps = [m, 2 * m, 5 * m, 10 * m, 15 * m, 30 * m, h, 2 * h, 3 * h, 6 * h, 12 * h, d, 2 * d, 7 * d, 14 * d, 30 * d, 60 * d, 90 * d, 180 * d, 365 * d]
        let raw = s.length / Double(max(1, count))
        let step = steps.first { $0 >= raw } ?? ceil(raw / (365 * d)) * 365 * d
        func offset(_ t: Double) -> Double { Double(zone.secondsFromGMT(for: Date(timeIntervalSince1970: t))) }
        let a = Int(floor((s.from + offset(s.from)) / step)), b = Int(ceil((s.to + offset(s.to)) / step))
        let at = (a...max(a, b)).map { k -> Double in
            // Local time to UTC, with the offset of that day.
            let local = Double(k) * step
            return local - offset(local - offset(s.from))
        }
        return (step, at.filter { $0 >= s.from && $0 <= s.to })
    }
}
