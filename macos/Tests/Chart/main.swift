// The chart's model: what the mouse does to the span on screen. Run by
// macos/scripts/chart-test.sh; the app has no test target.

import Foundation

/// Whether the next loads fail.
@MainActor enum Server { static var fails = false }

@MainActor func run() async {
    func check(_ c: Bool, _ m: String) { if !c { print("FAIL", m); exit(1) } else { print("ok  ", m) } }
    func near(_ a: Double, _ b: Double, _ by: Double = 2) -> Bool { abs(a - b) <= by }
    let now = 1_000_000.0, day = 86_400.0
    let start = now - 10 * day
    var asked: [(sensor: String, span: TimeSpan, points: Int)] = []
    let m = ChartModel(range: "86400", clock: { now - 1 })
    m.fetch = { sensor, span, points in
        asked.append((sensor, span, points))
        if Server.fails { throw CancellationError() }
        let from = max(span.from, start), n = 200
        guard from < span.to else { return nil }
        // A slope, with a hole in the middle.
        let v: [Double?] = (0..<n).map { (95..<105).contains($0) ? nil : 20 + Double($0) / 100 }
        return HistoryData(n: n, from: from, to: span.to, temperature: v, humidity: v, water: v, grams: v,
                           temperatureLine: v, humidityLine: v, waterLine: v, low: v, high: v)
    }
    // Until the view stands still and nothing more is loaded.
    func rest() async {
        for _ in 0..<200 {
            let (v, n) = (m.view, asked.count)
            try? await Task.sleep(for: .milliseconds(300))
            if v == m.view, n == asked.count { return }
        }
        check(false, "comes to rest")
    }

    m.show("A1B2")
    await rest()
    check(asked.isEmpty, "nothing is loaded without a chart on screen")
    m.appeared(big: false)
    await rest()
    check(m.loaded && m.view == TimeSpan(from: now - day, to: now), "shows the chosen range")
    check(asked.last!.span == TimeSpan(from: now - 2 * day, to: now) && asked.last!.points == 900, "loads a span more on each side, up to now")

    m.hover(0.5)
    let k = m.hovered!
    check(near(m.data!.time(k), now - day / 2, 1000), "the slot under the pointer")
    m.hover(nil)
    check(m.hovered == nil, "none without a pointer")
    check(m.data!.nearest(m.data!.time(101)) == 105 && m.data!.nearest(m.data!.time(98)) == 94, "a hole gives the nearest reading")

    m.dragBegan(0.75); m.hover(0.6); m.dragged(0.25)
    check(m.selection == 0.25...0.75 && m.hovered == nil, "dragging selects, in either direction")
    m.dragEnded(0.25, width: 400)
    check(m.selection == nil && m.zoomed && near(m.view.from, now - 0.75 * day) && near(m.view.to, now - 0.25 * day), "and zooms into the span")
    await rest()
    check(near(asked.last!.span.from, now - 1.25 * day) && near(asked.last!.span.to, now), "in finer steps")
    let zoomed = m.view
    m.dragBegan(0.5); m.dragEnded(0.505, width: 400)
    check(m.view == zoomed, "a click does not zoom")
    m.dragBegan(0.5); m.dragEnded(0.51, width: 4000)
    check(m.view == zoomed, "nor does a span under ten minutes")

    m.dragBegan(0); m.dragEnded(0.5, width: 400)
    check(near(m.view.length, day / 4), "zooms further")
    m.stepBack()
    check(m.view == zoomed, "a double-click steps back once")
    m.stepBack()
    check(!m.zoomed && m.view == TimeSpan(from: now - day, to: now), "and once more to the range")
    m.stepBack()
    check(!m.zoomed, "and stays there")
    await rest()

    // At 3/4 of the width: that time stays under the pointer.
    for _ in 0..<5 { m.scrolled(dx: 0, dy: -100, at: 0.75, width: 400) }
    check(m.zoomed && m.hovered == nil, "scrolling up zooms in")
    await rest()
    check(near(m.view.length, day * exp(-1), 5), "by the scrolled distance: \(m.view.length)")
    check(near(m.view.from + 0.75 * m.view.length, now - day / 4, 5), "around the pointer")
    check(m.fitted == m.view, "the scales fit where it arrives")
    let before = m.view
    m.scrolled(dx: -200, dy: 10, at: 0.1, width: 400)
    await rest()
    check(near(m.view.from, before.from - before.length / 2, 5) && near(m.view.length, before.length, 3), "sideways moves in time")
    m.scrolled(dx: 100_000, dy: 0, at: 0.1, width: 400)
    await rest()
    check(near(m.view.to, now, 3) && near(m.view.length, before.length, 5), "up to now")
    m.scrolled(dx: 0, dy: -100_000, at: 0.5, width: 400)
    await rest()
    check(near(m.view.length, 600, 3), "down to ten minutes")
    m.stepBack()
    check(!m.zoomed, "one double-click takes the scrolling back")
    await rest()

    let n = asked.count
    m.panBegan(1); m.panned(1.5)
    check(m.panning && near(m.view.to, now - day / 2), "the middle button moves in time")
    m.panned(0.5)
    check(near(m.view.to, now), "not past now")
    m.panned(4)
    check(near(m.view.to, now - 3 * day), "follows the pointer")
    await rest()
    check(asked.count > n && asked.last!.span.from < m.view.from, "loads on the way")
    m.panEnded()
    await rest()
    check(!m.panning && m.zoomed && near(m.view.to, now - 3 * day), "and stays where it was let go")

    m.show("C3D4")
    check(m.data == nil && near(m.view.to, now - 3 * day), "another room keeps the span")
    await rest()
    check(asked.last!.sensor == "C3D4", "and loads its own readings")

    m.choose(range: "all")
    await rest()
    check(!m.zoomed && m.view == TimeSpan(from: start, to: now), "all data starts at the first reading")
    m.refresh()
    await rest()
    check(m.view == TimeSpan(from: start, to: now), "also after a refresh")
    Server.fails = true
    m.refresh()
    await rest()
    check(m.data != nil, "a failed load keeps what was there")
    Server.fails = false
    m.zoom(to: TimeSpan(from: start - 5 * day, to: start - 4 * day))
    await rest()
    check(m.zoomed && m.loaded && m.extent(\.temperature) == nil, "a span without readings is empty")
    m.resetZoom()
    m.disappeared(big: false)
    m.appeared(big: true)
    await rest()
    check(asked.last!.points == 2000, "finer steps in the window")

    let chartBeforeSync = m.data
    func recovery(_ phase: String, _ enabled: Bool) -> HistoryRecovery {
        HistoryRecovery(phase: phase, gaps: enabled ? 1 : 0, manual: enabled, canSync: enabled,
                        lastResult: nil, retryAt: nil)
    }
    var tracking: ChartViewRequest?
    var requestCount = 0
    m.fetchViewed = { sensor, loaded, _, view in
        check(sensor == "C3D4" && loaded.from <= view.visible.from && loaded.to >= view.visible.to,
              "only the selected sensor and visible range are registered")
        tracking = view
        return ViewedHistory(chart: chartBeforeSync,
                             recovery: requestCount == 0 ? recovery("waiting", true) : recovery("no_gaps", false))
    }
    m.retry = { sensor, view, revision in
        check(sensor == "C3D4" && view == tracking?.id && revision == tracking?.revision,
              "sync uses the current chart revision")
        requestCount += 1
        return true
    }
    var closed: UInt64?
    m.closeView = { _, revision in closed = revision }
    m.reportHistoryView(true, big: true)
    await m.load()
    check(m.canSync, "sync is available for a visible gap")
    m.syncHistory()
    m.syncHistory()
    for _ in 0..<20 where m.recovery?.phase != "no_gaps" {
        await Task.yield()
    }
    check(requestCount == 1 && m.recovery?.phase == "no_gaps" && !m.canSync,
          "one retry refreshes the chart and removes the action when filled")
    m.reportHistoryView(false, big: true)
    check(closed.map { $0 > (tracking?.revision ?? 0) } == true && m.recovery == nil,
          "hiding the chart withdraws its recovery request")

    check(ChartModel.ticks(19.6...22.4, count: 3) == [20, 21, 22], "round values: \(ChartModel.ticks(19.6...22.4, count: 3))")
    check(ChartModel.ticks(5...5, count: 3).isEmpty, "none on an empty scale")
    let berlin = TimeZone(identifier: "Europe/Berlin")!
    // 2026-03-29, when the clocks go forward at 2 in Berlin.
    let dst = ChartModel.times(TimeSpan(from: 1_774_735_200, to: 1_774_735_200 + 3 * day), count: 3, zone: berlin)
    var cal = Calendar(identifier: .gregorian)
    cal.timeZone = berlin
    check(dst.step == day && !dst.at.isEmpty && dst.at.allSatisfy { cal.component(.hour, from: Date(timeIntervalSince1970: $0)) == 0 }, "days start at local midnight, also across a clock change")
    let hours = ChartModel.times(TimeSpan(from: now - day, to: now), count: 5, zone: berlin)
    check(hours.step == 21_600 && hours.at.count == 4, "every six hours on a day")
    print("chart model: ok")
}
await run()
