import CoreBluetooth
import Foundation
import Observation
import SwiftUI
import WebKit

/// The app's appearance: the system's, or one the person chose.
enum Appearance: String, CaseIterable, Identifiable {
    case system, light, dark
    var id: String { rawValue }
    var title: String {
        switch self {
        case .system: "System"
        case .light: "Light"
        case .dark: "Dark"
        }
    }
}

/// Where the readings come from: this device by itself, or a server chosen in
/// Settings, Advanced. Only a server can have air conditioners.
enum Source: String, CaseIterable, Identifiable {
    case local, server
    var id: String { rawValue }
    @MainActor var title: String { self == .local ? "\(Platform.device.prefix(1).uppercased())\(Platform.device.dropFirst())'s Bluetooth" : "Server" }
}

/// What the person chose and what the core answered.
@MainActor
@Observable
final class Store {
    /// The scene of now, temperature, nothing selected: for the Mac's menu
    /// bar and the widgets.
    var live: PlanScene? { didSet { liveChanged?(live) } }
    @ObservationIgnored var liveChanged: ((PlanScene?) -> Void)?
    /// The scene of the window, with what the person chose there.
    var scene: PlanScene? {
        didSet {
            #if os(macOS)
            if let scene, let path = UserDefaults.standard.string(forKey: "snapshot") { snapshot(scene, to: path) }
            #endif
        }
    }
    /// When each thermometer was last heard, to say how old a reading is.
    private(set) var seen: [String: Date] = [:]

    private func loadSeen() {
        struct Answer: Decodable {
            struct Sensor: Decodable {
                struct Reading: Decodable { let seen: Double }
                let sensor: String
                let reading: Reading?
            }
            let sensors: [Sensor]
        }
        let gen = generation
        Task {
            guard let data = await answer("/api/sensors"), gen == generation,
                  let a = try? JSONDecoder().decode(Answer.self, from: data) else { return }
            seen = Dictionary(a.sensors.compactMap { s in s.reading.map { (s.sensor, Date(timeIntervalSince1970: $0.seen)) } }, uniquingKeysWith: max)
        }
    }

    /// Whether the window is open: only then is its scene built.
    var windowOpen = false { didSet { if windowOpen { refresh() } } }
    var error: String?
    var loading = false
    /// A Bluetooth problem to show instead of the map, and whether System
    /// Settings can fix it.
    var bluetooth: String?
    var bluetoothDenied = false
    /// macOS has not asked the person about Bluetooth yet. It asks only
    /// after a button here, so its question does not come out of nowhere.
    var bluetoothAsk = false

    /// The app has never been set up on this device: no choice of a source,
    /// no readings, and the welcome was not finished.
    private(set) var firstRun = false

    func welcomeDone() {
        firstRun = false
        UserDefaults.standard.set(true, forKey: "welcomed")
    }

    func allowBluetooth() {
        bluetoothAsk = false
        bluetooth = "Waiting for you to allow Bluetooth…"
        access.request { [weak self] auth, state in self?.bluetoothChanged(auth, state) }
    }

    var layer = "t" { didSet { refresh() } }
    var idx: Int? { didSet { refresh() } }
    /// The chosen device: a thermometer or an air conditioner. The core
    /// gets a thermometer's ID as its selection; an air conditioner's panel
    /// is built from the scene here.
    var device: Device? {
        didSet {
            if case .sensor(let id) = device { sel = id } else { sel = nil }
        }
    }
    private var sel: String? { didSet { if sel != oldValue { refresh() } } }
    var range = UserDefaults.standard.string(forKey: "range") ?? "86400" {
        didSet {
            UserDefaults.standard.set(range, forKey: "range")
            chart.choose(range: range)
        }
    }
    /// The chosen room's chart, in the panel and large.
    let chart = ChartModel(range: UserDefaults.standard.string(forKey: "range") ?? "86400")
    /// The timeline's period: seconds, or "all".
    var span = UserDefaults.standard.string(forKey: "span") ?? "86400" {
        didSet {
            UserDefaults.standard.set(span, forKey: "span")
            idx = nil
            refresh()
        }
    }

    private(set) var source: Source
    var appearance: Appearance {
        didSet {
            UserDefaults.standard.set(appearance.rawValue, forKey: "appearance")
            #if os(macOS)
            NSApplication.shared.appearance = appearance.appearance
            #endif
        }
    }
    var degrees: Degrees {
        didSet {
            guard degrees != oldValue else { return }
            Degrees.current = degrees
            refresh()
            chart.refresh()
        }
    }
    private(set) var serverURL: String

    var syncThermometerClocks: Bool {
        didSet {
            UserDefaults.standard.set(syncThermometerClocks, forKey: "syncThermometerClocks")
            if source == .local, !demo {
                monitor?.setThermometerClockUpdates(enabled: syncThermometerClocks)
            }
        }
    }

    /// The Temtop air monitors to read, by the end of their serial numbers.
    var airMonitors: Set<String> {
        didSet {
            UserDefaults.standard.set(airMonitors.sorted(), forKey: "airMonitors")
            if let monitor, source == .local, !demo { readAirMonitors(monitor) }
        }
    }

    var airMonitorsInRange: [String] { source == .local && !demo ? monitor?.airMonitors() ?? [] : [] }

    private func readAirMonitors(_ monitor: Monitor) {
        do { try monitor.setAirMonitors(ids: airMonitors.sorted()) } catch { self.error = Self.text(error) }
    }

    /// The weather service that the person chose and the coordinates of home
    /// as they wrote them. Empty: the app asks no service, and shows the
    /// weather of its server if that one has a service.
    private(set) var weatherURL = UserDefaults.standard.string(forKey: "weatherURL") ?? ""
    private(set) var weatherHome = UserDefaults.standard.string(forKey: "weatherHome") ?? ""

    func useWeather(url: String, home: String) {
        (weatherURL, weatherHome) = (url, home)
        UserDefaults.standard.set(url, forKey: "weatherURL")
        UserDefaults.standard.set(home, forKey: "weatherHome")
        if let monitor, !demo { askWeather(monitor) }
        refresh()
    }

    private func askWeather(_ monitor: Monitor) {
        do { try monitor.setWeather(url: weatherURL, home: weatherHome) } catch { self.error = Self.text(error) }
    }

    /// Whether the person bought the full version (see Purchase).
    var full: Bool {
        didSet {
            guard full != oldValue else { return }
            UserDefaults.standard.set(full, forKey: "full")
            // A refund: the server is a part of it.
            if !full, source == .server { useBluetooth() } else { refresh() }
        }
    }
    static let freeThermometers = 4
    /// The thermometers to show without the full version. Empty: the app
    /// takes those on the plan first.
    var chosen: [String] {
        didSet {
            UserDefaults.standard.set(chosen, forKey: "chosenThermometers")
            refresh()
        }
    }
    /// All thermometers with readings, shown or not. Empty in the full version.
    var thermometers: [PlanScene.Listed] { full ? [] : live?.thermometers ?? [] }
    /// The example home shows everything.
    private var limit: Int? { full || demo && Pictures.limit == nil ? nil : Pictures.limit ?? Self.freeThermometers }

    private(set) var monitor: Monitor?
    #if os(iOS)
    /// What the widgets were last told, and when (see `tellWidgets`).
    @ObservationIgnored var widgetsKey = ""
    @ObservationIgnored var widgetsTold = Date.distantPast
    private(set) var serverLastRead: Date?
    @ObservationIgnored private var snapshotWritten = Date.distantPast

    private struct ServerSnapshot: Codable {
        let address: String
        let date: Date
        let scene: String

        @MainActor static var file: URL { Store.dataFolder.appendingPathComponent("server-snapshot.json") }
    }

    private func restoreServerSnapshot() {
        guard let data = try? Data(contentsOf: ServerSnapshot.file),
              let saved = try? JSONDecoder().decode(ServerSnapshot.self, from: data),
              saved.address == serverURL, let scene = try? PlanScene.decode(saved.scene) else { return }
        (self.live, self.scene, serverLastRead) = (scene, scene, saved.date)
        error = "Trying to reach the server."
    }

    private func saveServerSnapshot(_ scene: String) {
        let now = Date()
        serverLastRead = now
        guard now.timeIntervalSince(snapshotWritten) >= 30 else { return }
        let snapshot = ServerSnapshot(address: serverURL, date: now, scene: scene)
        guard let data = try? JSONEncoder().encode(snapshot),
              (try? data.write(to: ServerSnapshot.file, options: [.atomic, .completeFileProtection])) != nil else { return }
        snapshotWritten = now
    }
    #endif
    /// The example flat with made-up readings is on screen, not the
    /// person's own thermometers. Not kept: the next start is the real one.
    private(set) var demo = false
    /// The air conditioners, live, with the person's changes shown at once
    /// (see `changeAc`). Nil until the core answers.
    var acs: AcState?
    /// A failed change, shown in the air conditioner's panel.
    var acError: String?
    /// Whether the chosen room's chart is open large, over the window.
    var chartOpen = false
    /// The open card about comfort: of a room, of the outside, or the tips of
    /// the home.
    var card: ComfortCard?
    /// The server does not answer, so what is shown are the last readings.
    var serverOffline: Bool { source == .server && !demo && error != nil }
    /// How the rooms feel and what to do follow from what is measured now.
    var advice: PlanScene? { serverOffline ? nil : scene }
    /// Whether the sign-in sheet is open.
    var signingIn = false
    private var acLocal: [String: AcLocal] = [:]
    private var acPoll: Timer?
    private var acBusy = false

    private struct AcLocal {
        var cmd = AcCommand()
        var timer: Timer?
        var inFlight = false
    }

    private let access = BluetoothAccess()
    private var timer: Timer?
    private var early: Timer?
    /// When the current source started to answer.
    private var opened = Date.distantPast
    private var generation = 0

    init() {
        #if os(macOS)
        let wasReset = Self.finishReset()
        #else
        let wasReset = false
        #endif
        let url = UserDefaults.standard.string(forKey: "serverURL") ?? ""
        serverURL = url
        source = url.isEmpty ? .local : Source(rawValue: UserDefaults.standard.string(forKey: "source") ?? "") ?? .local
        let bought = Purchase.unlocked || Pictures.full ?? UserDefaults.standard.bool(forKey: "full")
        full = bought
        if !bought { source = .local }
        chosen = UserDefaults.standard.stringArray(forKey: "chosenThermometers") ?? []
        degrees = Degrees.current
        syncThermometerClocks = UserDefaults.standard.bool(forKey: "syncThermometerClocks")
        airMonitors = Set(UserDefaults.standard.stringArray(forKey: "airMonitors") ?? [])
        appearance = Appearance(rawValue: UserDefaults.standard.string(forKey: "appearance") ?? "") ?? .system
        menuSensor = UserDefaults.standard.string(forKey: "menuSensor") ?? ""
        menuTemperature = UserDefaults.standard.object(forKey: "menuTemperature") == nil ? true : UserDefaults.standard.bool(forKey: "menuTemperature")
        menuHumidity = UserDefaults.standard.object(forKey: "menuHumidity") == nil ? false : UserDefaults.standard.bool(forKey: "menuHumidity")
        menuCO2 = UserDefaults.standard.bool(forKey: "menuCO2")
        #if os(macOS)
        NSApplication.shared.appearance = appearance.appearance
        #endif
        firstRun = wasReset || UserDefaults.standard.string(forKey: "snapshot") == nil
            && !UserDefaults.standard.bool(forKey: "welcomed")
            && UserDefaults.standard.string(forKey: "source") == nil
            && !FileManager.default.fileExists(atPath: Self.dataFolder.appendingPathComponent("history.db").path)
        #if os(macOS)
        // The editor's picture needs only the config file.
        if UserDefaults.standard.bool(forKey: "snapshotEditor"), let path = UserDefaults.standard.string(forKey: "snapshot") {
            DispatchQueue.main.async { PlanEditorWindow.snapshot(store: self, to: path) }
            return
        }
        #endif
        chart.fetch = { [weak self] in try await self?.history($0, $1, $2) }
        #if os(macOS)
        chart.fetchViewed = { [weak self] sensor, span, points, view in
            guard let monitor = self?.monitor else { throw CancellationError() }
            return try await Task.detached {
                let tracking = HistoryView(id: view.id, revision: view.revision,
                                           from: Int64(floor(view.visible.from)), to: Int64(ceil(view.visible.to)))
                let json = try monitor.chartInView(sensor: sensor, from: Int64(span.from), to: Int64(span.to),
                                                   points: Int64(points), view: tracking)
                let decoder = JSONDecoder()
                decoder.keyDecodingStrategy = .convertFromSnakeCase
                decoder.dateDecodingStrategy = .secondsSince1970
                let response = try decoder.decode(ViewedHistory.self, from: Data(json.utf8))
                return ViewedHistory(chart: response.chart?.onScale(), recovery: response.recovery)
            }.value
        }
        chart.retry = { [weak self] sensor, view, revision in
            guard let monitor = self?.monitor else { throw CancellationError() }
            return try await Task.detached { try monitor.syncHistory(sensor: sensor, view: view, revision: revision) }.value
        }
        chart.closeView = { [weak self] view, revision in
            guard let monitor = self?.monitor else { return }
            Task.detached { monitor.closeHistoryView(view: view, revision: revision) }
        }
        #endif
        restart()
        if UserDefaults.standard.string(forKey: "snapshot") != nil {
            windowOpen = true
            // `-snapshotHover 0.4`: the pointer over the chart, as a part
            // of its width.
            if UserDefaults.standard.object(forKey: "snapshotHover") != nil {
                chart.hover(UserDefaults.standard.double(forKey: "snapshotHover"))
            }
            // `-snapshotDevice sensor:<id>` or `ac:<name>` chooses a device.
            if let d = UserDefaults.standard.string(forKey: "snapshotDevice"), let colon = d.firstIndex(of: ":") {
                let v = String(d[d.index(after: colon)...])
                device = d.hasPrefix("ac:") ? .ac(v) : .sensor(v)
            }
        }
        startTimers()
    }

    private func startTimers() {
        // Right after a start, thermometers are heard one by one: show each
        // soon, not at the next half minute.
        early = Timer.scheduledTimer(withTimeInterval: 3, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.source == .local || self.demo, Date().timeIntervalSince(self.opened) < 120 else { return }
                self.refresh()
            }
        }
        timer = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.refresh()
                self?.chart.refresh()
            }
        }
    }

    /// The core's chart for a span of time.
    private func history(_ sensor: String, _ span: TimeSpan, _ points: Int) async throws -> HistoryData? {
        guard let monitor else { throw CancellationError() }
        return try await Task.detached {
            let json = try monitor.chart(sensor: sensor, from: Int64(span.from), to: Int64(span.to), points: Int64(points))
            let d = JSONDecoder()
            d.keyDecodingStrategy = .convertFromSnakeCase
            return try d.decode(HistoryData?.self, from: Data(json.utf8))?.onScale()
        }.value
    }

    /// The history on this device, to save or send. A server keeps its own.
    var historyFile: HistoryFile? {
        guard let monitor, source == .local || demo else { return nil }
        return HistoryFile(monitor: monitor, fahrenheit: degrees == .fahrenheit)
    }

    /// Deletes the config and everything else the app keeps, and the
    /// recorded history too if asked.
    static func deleteFiles(history: Bool) {
        let files = (try? FileManager.default.contentsOfDirectory(at: dataFolder, includingPropertiesForKeys: nil)) ?? []
        for f in files where history || !f.lastPathComponent.hasPrefix("history.db") {
            try? FileManager.default.removeItem(at: f)
        }
        if let id = Bundle.main.bundleIdentifier { UserDefaults.standard.removePersistentDomain(forName: id) }
    }

    /// The app as new, without another start: a phone's app cannot start
    /// itself again.
    func startOver(history: Bool) {
        syncThermometerClocks = false
        airMonitors = []
        (weatherURL, weatherHome) = ("", "")
        monitor = nil
        Self.deleteFiles(history: history)
        #if os(iOS)
        forgetWidgets()
        #endif
        chosen = []
        demo = false
        serverURL = ""
        source = .local
        appearance = .system
        Degrees.forget()
        degrees = Degrees.current
        layer = "t"
        idx = nil
        device = nil
        span = "86400"
        range = "86400"
        // The choices above were written down again.
        if let id = Bundle.main.bundleIdentifier { UserDefaults.standard.removePersistentDomain(forName: id) }
        // What was bought stays.
        UserDefaults.standard.set(full, forKey: "full")
        firstRun = true
        restart()
    }

    /// Shows the example flat, or goes back from it.
    func showDemo(_ on: Bool) {
        guard demo != on else { return }
        demo = on
        idx = nil
        // Its thermometers are not the person's own.
        device = nil
        restart()
    }

    /// The app goes to the background: what was heard in this minute is
    /// kept now, because the system may stop the app at any moment.
    func pause(then done: @escaping @MainActor () -> Void) {
        guard let monitor else { return done() }
        Task {
            await Task.detached { try? monitor.pause() }.value
            #if os(iOS)
            await tellWidgets(now: true)
            #endif
            done()
        }
    }

    /// The app is in front again: listens anew and shows what is new.
    func resume() {
        guard let monitor else { return }
        monitor.resume()
        opened = Date()
        refresh()
        chart.refresh()
    }

    /// The folder for the history database and the config, inside the
    /// app's sandbox container.
    static var dataFolder: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        // The app's first name: the data of those who had it stays in place.
        let dir = base.appendingPathComponent("ThermoPro Monitor", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    static var configFile: URL { dataFolder.appendingPathComponent("config.json") }

    /// What the menu bar shows: the sensor ("" for the inside average)
    /// and which readings.
    var menuSensor: String {
        didSet { UserDefaults.standard.set(menuSensor, forKey: "menuSensor") }
    }
    var menuTemperature: Bool {
        didSet {
            UserDefaults.standard.set(menuTemperature, forKey: "menuTemperature")
        }
    }
    var menuHumidity: Bool {
        didSet {
            UserDefaults.standard.set(menuHumidity, forKey: "menuHumidity")
        }
    }
    var menuCO2: Bool {
        didSet { UserDefaults.standard.set(menuCO2, forKey: "menuCO2") }
    }

    /// The menu bar text. The panel's scene is on the temperature layer, so
    /// a pin's text is its temperature and its second line its humidity;
    /// the average comes from the tiles.
    var menuTitle: String {
        if menuIconOnly { return "" }
        guard let s = live else { return "–" }
        var t: String?, h: String?
        if menuSensor.isEmpty {
            t = s.top.first(where: { $0.icon == "i-home" })?.value
            h = s.top.first(where: { $0.icon == "i-drop" })?.value
        } else if let pin = s.pins.first(where: { $0.sensor == menuSensor }) {
            t = pin.text
            h = pin.sub.hasSuffix("%") ? pin.sub : nil
        } else {
            return "–"
        }
        let parts = [menuTemperature ? t : nil, menuHumidity ? h : nil, menuCO2 ? menuSensorCO2 : nil].compactMap { $0 }
        return parts.isEmpty ? "–" : parts.joined(separator: " ")
    }

    /// The CO₂ for the menu bar. A thermometer has none, so the one from an
    /// air monitor in the same room stands in.
    var menuSensorCO2: String? {
        guard let s = live else { return nil }
        if menuSensor.isEmpty { return s.top.first(where: { $0.icon == "i-co2" })?.value }
        guard let pin = s.pins.first(where: { $0.sensor == menuSensor }) else { return nil }
        if let co2 = pin.co2 { return co2 }
        guard let room = pin.room else { return nil }
        return s.pins.first(where: { $0.room == room && $0.co2 != nil })?.co2
    }

    var hasCO2: Bool { live?.pins.contains { $0.co2 != nil } == true }

    /// No reading is chosen: no text at all.
    var menuIconOnly: Bool { !menuTemperature && !menuHumidity && !menuCO2 }

    var menuIcon: String {
        if menuTemperature || menuIconOnly { return "thermometer.medium" }
        return menuHumidity ? "drop" : "carbon.dioxide.cloud"
    }

    /// The sensors to choose from, by the names the plan gives them.
    var sensors: [(id: String, title: String)] {
        (live?.pins ?? []).map { ($0.sensor, $0.title) }
    }

    /// Reads a server from now on, if a thermopro-monitor answers there
    /// with everything the app needs. If not, nothing changes.
    func useServer(_ url: String) async throws -> ServerInfo {
        let info = try await Task.detached { try checkServer(url: url) }.value
        try Task.checkCancellation()
        serverURL = info.url
        source = .server
        demo = false
        // Whoever chose a server has set the app up.
        welcomeDone()
        UserDefaults.standard.set(serverURL, forKey: "serverURL")
        UserDefaults.standard.set(source.rawValue, forKey: "source")
        restart()
        return info
    }

    /// Back to this device's own Bluetooth. The address stays for the next time.
    func useBluetooth() {
        guard source != .local else { return }
        source = .local
        demo = false
        UserDefaults.standard.set(source.rawValue, forKey: "source")
        restart()
    }

    /// Whether the server has air conditioners to show. Without them the app
    /// says nothing about any.
    var hasAirConditioners: Bool { acs?.enabled == true }

    /// An error of the core as a sentence.
    static func text(_ e: Error) -> String {
        if case MonitorError.Failed(let message) = e { return message }
        return e.localizedDescription
    }

    private func dropAcSelection() {
        if case .ac = device { device = nil }
        signingIn = false
    }

    func restart() {
        chart.clear()
        monitor = nil
        chartOpen = false
        dropAcSelection()
        live = nil
        scene = nil
        seen = [:]
        acs = nil
        acError = nil
        for pending in acLocal.values { pending.timer?.invalidate() }
        acLocal = [:]
        acPoll?.invalidate()
        acPoll = nil
        acBusy = false
        error = nil
        #if os(iOS)
        serverLastRead = nil
        snapshotWritten = .distantPast
        #endif
        bluetooth = nil
        bluetoothDenied = false
        bluetoothAsk = false
        generation += 1
        // A plan still being made is of the old generation and is dropped
        // when it is done, so nothing waits for it.
        windowBusy = false
        windowPending = nil
        if demo {
            let offset = Int64(TimeZone.current.secondsFromGMT())
            return open { try Monitor.demo(utcOffset: offset) }
        }
        switch source {
        case .local:
            if CBManager.authorization == .notDetermined {
                bluetoothAsk = true
                bluetooth = "The thermometers send their readings over Bluetooth. Allow the app to listen to them."
            } else {
                access.request { [weak self] auth, state in self?.bluetoothChanged(auth, state) }
            }
        case .server:
            #if os(iOS)
            restoreServerSnapshot()
            #endif
            let url = serverURL
            open { try Monitor.server(url: url) }
        }
    }

    private func bluetoothChanged(_ auth: CBManagerAuthorization, _ state: CBManagerState) {
        guard source == .local, !demo else { return }
        bluetoothDenied = false
        switch auth {
        case .denied, .restricted:
            bluetooth = "Bluetooth access is off for this app. Allow it in \(Platform.settings), then come back."
            bluetoothDenied = true
            return
        case .notDetermined:
            bluetooth = "Waiting for you to allow Bluetooth…"
            return
        default:
            break
        }
        switch state {
        case .poweredOff:
            bluetooth = "Bluetooth is off. Turn it on to hear the thermometers."
        case .unsupported:
            bluetooth = "There is no Bluetooth Low Energy on \(Platform.device)."
        default:
            bluetooth = nil
        }
        if monitor == nil, state == .poweredOn {
            let config = FileManager.default.fileExists(atPath: Self.configFile.path) ? Self.configFile.path : nil
            let db = Self.dataFolder.appendingPathComponent("history.db").path
            open { try Monitor.local(configPath: config, databasePath: db) }
        }
    }

    private func open(_ make: @escaping @Sendable () throws -> Monitor) {
        let gen = generation
        loading = true
        Task.detached {
            let result = Result { try make() }
            await MainActor.run {
                guard gen == self.generation else { return }
                self.loading = false
                switch result {
                case .success(let m):
                    if self.source == .local, !self.demo {
                        m.setThermometerClockUpdates(enabled: self.syncThermometerClocks)
                        self.readAirMonitors(m)
                    }
                    if !self.demo { self.askWeather(m) }
                    self.monitor = m
                    self.opened = Date()
                    // A sign-in from before: WebKit keeps its cookies.
                    self.restoreSession()
                case .failure(let e):
                    self.error = Self.text(e)
                }
            }
        }
    }

    func refresh() {
        guard monitor != nil else { return }
        loadAcs()
        #if os(iOS)
        loadSeen()
        #endif
        build(["layer": "t", "heat_cols": 48], liveSnapshot: true) {
            self.live = $0
            #if os(iOS)
            Task { await self.tellWidgets() }
            #endif
        }
        // The window's scene is built ahead once, so the window opens with
        // its plan; after that only while it is open.
        guard windowOpen || scene == nil else { return }
        var view: [String: Any] = ["layer": layer, "heat_cols": 96, "chart": false, "span": span]
        if let idx { view["idx"] = idx }
        if let sel { view["sel"] = sel }
        // While the window's scene is being built, keep only the newest
        // request: playing the timeline asks faster than a server answers.
        if windowBusy {
            windowPending = view
            return
        }
        windowBusy = true
        build(view) { scene in
            self.chart.show(scene.panel?.sensor)
            self.scene = scene
            self.windowBusy = false
            if let next = self.windowPending {
                self.windowPending = nil
                self.windowBusy = true
                self.build(next) { s in
                    self.chart.show(s.panel?.sensor)
                    self.scene = s
                    self.windowBusy = false
                }
            }
        }
    }

    private var windowBusy = false
    private var windowPending: [String: Any]?

    /// The server's host, whose cookies are the session.
    private var serverHost: String? {
        source == .server && !demo ? URL(string: serverURL.trimmingCharacters(in: .whitespaces))?.host : nil
    }

    private func cookies(_ all: [HTTPCookie]) -> String? {
        guard let host = serverHost else { return nil }
        let mine = all.filter { c in
            let d = c.domain.hasPrefix(".") ? String(c.domain.dropFirst()) : c.domain
            return host == d || host.hasSuffix("." + d)
        }
        return mine.isEmpty ? nil : mine.map { "\($0.name)=\($0.value)" }.joined(separator: "; ")
    }

    private func restoreSession() {
        WKWebsiteDataStore.default().httpCookieStore.getAllCookies { all in
            MainActor.assumeIsolated {
                self.monitor?.setSession(cookies: self.cookies(all))
                self.refresh()
            }
        }
    }

    /// The sign-in sheet reached the server again: its cookies are the
    /// session.
    func finishSignIn() {
        signingIn = false
        WKWebsiteDataStore.default().httpCookieStore.getAllCookies { all in
            MainActor.assumeIsolated {
                self.monitor?.setSession(cookies: self.cookies(all))
                self.acError = nil
                self.loadAcs()
            }
        }
    }

    func signOut() {
        let store = WKWebsiteDataStore.default().httpCookieStore
        store.getAllCookies { all in
            MainActor.assumeIsolated {
                let host = self.serverHost ?? ""
                for c in all where host.hasSuffix(c.domain.hasPrefix(".") ? String(c.domain.dropFirst()) : c.domain) {
                    store.delete(c)
                }
                self.monitor?.setSession(cookies: nil)
                self.loadAcs()
            }
        }
    }

    /// The air conditioners as shown: the core's answer with the changes
    /// not yet sent on top.
    func ac(_ name: String) -> AcUnit? {
        guard let u = acs?.units.first(where: { $0.name == name }) else { return nil }
        return acLocal[name].map { $0.cmd.applied(to: u) } ?? u
    }

    func acSending(_ name: String) -> Bool {
        acLocal[name] != nil || !(acs?.units.first { $0.name == name }?.pending ?? []).isEmpty
    }

    private func loadAcs(then: (@MainActor () -> Void)? = nil) {
        guard let monitor, !acBusy else { return }
        acBusy = true
        let gen = generation
        Task.detached {
            let state = try? JSONDecoder().decode(AcState.self, from: Data(monitor.airConditioners().utf8))
            await MainActor.run {
                guard gen == self.generation else { return }
                self.acBusy = false
                self.acs = state
                if state?.enabled == false { self.dropAcSelection() }
                then?()
            }
        }
    }

    var canChangeAc: Bool {
        #if os(iOS)
        if serverOffline { return false }
        #endif
        return acs?.enabled == true && acs?.canChange == true
    }

    /// A change shows at once and goes to the server after a short pause,
    /// as on the page: a few taps on + or − make one command. The server
    /// keeps it as pending until the unit confirms it through its cloud,
    /// from 2 seconds to a minute; until then the app asks every 2 seconds.
    func changeAc(_ name: String, _ cmd: AcCommand) {
        guard canChangeAc, !cmd.isEmpty else { return }
        acError = nil
        var l = acLocal[name] ?? AcLocal()
        l.cmd.merge(cmd)
        l.timer?.invalidate()
        l.timer = nil
        if !l.inFlight {
            let wait = cmd.temperature != nil ? 0.7 : 0.15
            l.timer = Timer.scheduledTimer(withTimeInterval: wait, repeats: false) { [weak self] _ in
                MainActor.assumeIsolated { self?.sendAc(name) }
            }
        }
        acLocal[name] = l
    }

    private func sendAc(_ name: String) {
        guard canChangeAc else {
            acLocal[name] = nil
            return
        }
        guard let monitor, var l = acLocal[name],
              let body = try? JSONEncoder().encode(l.cmd), let json = String(data: body, encoding: .utf8) else { return }
        let sent = l.cmd
        l.timer = nil
        l.inFlight = true
        acLocal[name] = l
        let gen = generation
        Task.detached {
            let result = Result { try monitor.changeAirConditioner(name: name, commandJson: json) }
            await MainActor.run {
                guard gen == self.generation, var l = self.acLocal[name] else { return }
                l.inFlight = false
                let rest = l.cmd.minus(sent)
                if case .failure(let e) = result {
                    self.acError = Self.text(e)
                    self.acLocal[name] = nil
                    // A session that ran out shows as signed out.
                    self.loadAcs()
                } else if !rest.isEmpty {
                    l.cmd = rest
                    self.acLocal[name] = l
                    self.sendAc(name)
                    return
                } else {
                    self.acLocal[name] = nil
                }
                // Keep the sent values shown until the server's answer has them.
                if case .success = result { self.acLocal[name] = AcLocal(cmd: sent) }
                self.loadAcs { if self.acLocal[name]?.inFlight == false, self.acLocal[name]?.timer == nil { self.acLocal[name] = nil } }
                self.refresh()
                self.pollAcs()
            }
        }
    }

    private func pollAcs() {
        guard acPoll == nil else { return }
        acPoll = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.loadAcs {
                    let pending = self.acs?.units.contains { !($0.pending ?? []).isEmpty } ?? false
                    if !pending && self.acLocal.isEmpty {
                        self.acPoll?.invalidate()
                        self.acPoll = nil
                        self.refresh()
                    }
                }
            }
        }
    }

    private func build(_ view: [String: Any], liveSnapshot: Bool = false, _ done: @escaping @MainActor (PlanScene) -> Void) {
        var view = view
        view["fahrenheit"] = degrees == .fahrenheit
        if let limit {
            view["limit"] = limit
            view["chosen"] = chosen
        }
        guard let monitor,
              let data = try? JSONSerialization.data(withJSONObject: view),
              let json = String(data: data, encoding: .utf8) else { return }
        let gen = generation
        Task.detached {
            #if DEBUG
            // `-slowPlan 5`: a plan takes 5 seconds, for the tests.
            let slow = UserDefaults.standard.double(forKey: "slowPlan")
            if slow > 0 { try? await Task.sleep(for: .seconds(slow)) }
            #endif
            let result = Result {
                let raw = try monitor.scene(viewJson: json)
                let scene = try PlanScene.decode(raw)
                // The heat picture is made here, so drawing does not wait.
                _ = HeatPicture.image(for: scene)
                return (scene, raw)
            }
            await MainActor.run {
                guard gen == self.generation else { return }
                switch result {
                case .success(let (scene, raw)):
                    done(scene)
                    self.error = nil
                    #if os(iOS)
                    if liveSnapshot, self.source == .server, !self.demo {
                        self.saveServerSnapshot(raw)
                    }
                    #endif
                case .failure(let e):
                    self.error = Self.text(e)
                    self.windowBusy = false
                }
            }
        }
    }

    /// The server's page, which is its plan editor, in the browser.
    func openServerPage() {
        if let url = URL(string: serverURL.trimmingCharacters(in: .whitespaces)) {
            Platform.open(url)
        }
    }

    /// The service's answer to one of its API paths, such as
    /// /api/discover for the plan editor, or nil.
    func answer(_ path: String) async -> Data? {
        // Right after a new config the service is still starting.
        for _ in 0..<50 where monitor == nil {
            try? await Task.sleep(for: .milliseconds(100))
        }
        guard let monitor else { return nil }
        return await Task.detached { try? Data(monitor.answer(path: path).utf8) }.value
    }

    /// The thermometers heard in the last ten minutes.
    func heardNow() async -> [HeardSensor]? {
        struct Answer: Decodable { let sensors: [HeardSensor] }
        guard let data = await answer("/api/discover") else { return nil }
        return try? JSONDecoder().decode(Answer.self, from: data).sensors
    }

    /// Deletes a thermometer's history.
    func forget(_ sensor: String) async throws {
        guard let monitor else { throw MonitorError.Failed(reason: "The app is still starting. Try again in a moment.") }
        try await Task.detached { try monitor.forgetSensor(sensor: sensor) }.value
    }

    /// Copies a config file into the app's folder and restarts with it.
    @discardableResult
    func useConfig(_ url: URL) -> Bool {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            return try useConfig(Data(contentsOf: url))
        } catch {
            self.error = "Could not use \(url.lastPathComponent): \(Self.text(error))"
            return false
        }
    }

    /// Keeps a config, after the checks the server makes, and restarts with
    /// it.
    @discardableResult
    func useConfig(_ data: Data) throws -> Bool {
        try checkConfig(json: String(decoding: data, as: UTF8.self))
        try data.write(to: Self.configFile, options: .atomic)
        restart()
        return true
    }
}
