import SwiftUI
import AppKit
import CoreBluetooth
import Foundation
import Observation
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
    var appearance: NSAppearance? {
        switch self {
        case .system: nil
        case .light: NSAppearance(named: .aqua)
        case .dark: NSAppearance(named: .darkAqua)
        }
    }
}

/// Where the readings come from: this Mac by itself, or a server chosen in
/// Settings, Advanced. Only a server can have air conditioners.
enum Source: String, CaseIterable, Identifiable {
    case local, server
    var id: String { rawValue }
    var title: String { self == .local ? "This Mac's Bluetooth" : "Server" }
}

/// What the person chose and what the core answered.
enum Device: Hashable {
    case sensor(String)
    case ac(String)
}

@MainActor
@Observable
final class Store {
    /// The scene of the menu bar panel: now, temperature, nothing selected.
    var live: PlanScene?
    /// The scene of the window, with what the person chose there.
    var scene: PlanScene? {
        didSet { if let scene, let path = UserDefaults.standard.string(forKey: "snapshot") { snapshot(scene, to: path) } }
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

    /// The app has never been set up on this Mac: no choice of a source,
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
            NSApplication.shared.appearance = appearance.appearance
        }
    }
    private(set) var serverURL: String

    private var monitor: Monitor?
    /// The air conditioners, live, with the person's changes shown at once
    /// (see `changeAc`). Nil until the core answers.
    var acs: AcState?
    /// A failed change, shown in the air conditioner's panel.
    var acError: String?
    /// Whether the chosen room's chart is open large, over the window.
    var chartOpen = false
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
    private static func finishReset() -> Bool {
        let defaults = UserDefaults.standard
        guard let what = defaults.string(forKey: "reset") else { return false }
        // Wait until the old instance has closed the database, 10 s at most.
        let old = pid_t(defaults.integer(forKey: "resetAfter"))
        for _ in 0..<100 where old > 0 && old != getpid() {
            if kill(old, 0) != 0, errno == ESRCH { break }
            usleep(100_000)
        }
        let files = (try? FileManager.default.contentsOfDirectory(at: dataFolder, includingPropertiesForKeys: nil)) ?? []
        for f in files where what == "all" || !f.lastPathComponent.hasPrefix("history.db") {
            try? FileManager.default.removeItem(at: f)
        }
        if let id = Bundle.main.bundleIdentifier { defaults.removePersistentDomain(forName: id) }
        return true
    }

    init() {
        let wasReset = Self.finishReset()
        let url = UserDefaults.standard.string(forKey: "serverURL") ?? ""
        serverURL = url
        source = url.isEmpty ? .local : Source(rawValue: UserDefaults.standard.string(forKey: "source") ?? "") ?? .local
        appearance = Appearance(rawValue: UserDefaults.standard.string(forKey: "appearance") ?? "") ?? .system
        menuSensor = UserDefaults.standard.string(forKey: "menuSensor") ?? ""
        menuTemperature = UserDefaults.standard.object(forKey: "menuTemperature") == nil ? true : UserDefaults.standard.bool(forKey: "menuTemperature")
        menuHumidity = UserDefaults.standard.object(forKey: "menuHumidity") == nil ? false : UserDefaults.standard.bool(forKey: "menuHumidity")
        NSApplication.shared.appearance = appearance.appearance
        firstRun = wasReset || UserDefaults.standard.string(forKey: "snapshot") == nil
            && !UserDefaults.standard.bool(forKey: "welcomed")
            && UserDefaults.standard.string(forKey: "source") == nil
            && !FileManager.default.fileExists(atPath: Self.dataFolder.appendingPathComponent("history.db").path)
        // The editor's picture needs only the config file.
        if UserDefaults.standard.bool(forKey: "snapshotEditor"), let path = UserDefaults.standard.string(forKey: "snapshot") {
            DispatchQueue.main.async { PlanEditorWindow.snapshot(store: self, to: path) }
            return
        }
        chart.fetch = { [weak self] in try await self?.history($0, $1, $2) }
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
        // Right after a start, thermometers are heard one by one: show each
        // soon, not at the next half minute.
        early = Timer.scheduledTimer(withTimeInterval: 3, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.source == .local, Date().timeIntervalSince(self.opened) < 120 else { return }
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
            return try d.decode(HistoryData?.self, from: Data(json.utf8))
        }.value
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
        let parts = [menuTemperature ? t : nil, menuHumidity ? h : nil].compactMap { $0 }
        return parts.isEmpty ? "–" : parts.joined(separator: " ")
    }

    /// Neither the temperature nor the humidity: no text at all.
    var menuIconOnly: Bool { !menuTemperature && !menuHumidity }

    var menuIcon: String { menuHumidity && !menuTemperature ? "drop" : "thermometer.medium" }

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
        UserDefaults.standard.set(serverURL, forKey: "serverURL")
        UserDefaults.standard.set(source.rawValue, forKey: "source")
        restart()
        return info
    }

    /// Back to this Mac's own Bluetooth. The address stays for the next time.
    func useBluetooth() {
        guard source != .local else { return }
        source = .local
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
        monitor = nil
        chartOpen = false
        dropAcSelection()
        live = nil
        scene = nil
        acs = nil
        acError = nil
        acLocal = [:]
        error = nil
        bluetooth = nil
        bluetoothDenied = false
        bluetoothAsk = false
        chart.clear()
        generation += 1
        switch source {
        case .local:
            if CBManager.authorization == .notDetermined {
                bluetoothAsk = true
                bluetooth = "The thermometers send their readings over Bluetooth. Allow the app to listen to them."
            } else {
                access.request { [weak self] auth, state in self?.bluetoothChanged(auth, state) }
            }
        case .server:
            let url = serverURL
            open { try Monitor.server(url: url) }
        }
    }

    private func bluetoothChanged(_ auth: CBManagerAuthorization, _ state: CBManagerState) {
        guard source == .local else { return }
        bluetoothDenied = false
        switch auth {
        case .denied, .restricted:
            bluetooth = "Bluetooth access is off for this app. Allow it in System Settings, then come back."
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
            bluetooth = "This Mac has no Bluetooth Low Energy."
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
        build(["layer": "t", "heat_cols": 48]) { self.live = $0 }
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
        source == .server ? URL(string: serverURL.trimmingCharacters(in: .whitespaces))?.host : nil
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
                self.acBusy = false
                guard gen == self.generation else { return }
                self.acs = state
                if state?.enabled == false { self.dropAcSelection() }
                then?()
            }
        }
    }

    /// A change shows at once and goes to the server after a short pause,
    /// as on the page: a few taps on + or − make one command. The server
    /// keeps it as pending until the unit confirms it through its cloud,
    /// from 2 seconds to a minute; until then the app asks every 2 seconds.
    func changeAc(_ name: String, _ cmd: AcCommand) {
        guard acs?.canChange == true, !cmd.isEmpty else { return }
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
        guard let monitor, var l = acLocal[name],
              let body = try? JSONEncoder().encode(l.cmd), let json = String(data: body, encoding: .utf8) else { return }
        let sent = l.cmd
        l.timer = nil
        l.inFlight = true
        acLocal[name] = l
        Task.detached {
            let result = Result { try monitor.changeAirConditioner(name: name, commandJson: json) }
            await MainActor.run {
                guard var l = self.acLocal[name] else { return }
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

    private func build(_ view: [String: Any], _ done: @escaping @MainActor (PlanScene) -> Void) {
        guard let monitor,
              let data = try? JSONSerialization.data(withJSONObject: view),
              let json = String(data: data, encoding: .utf8) else { return }
        let gen = generation
        Task.detached {
            let result = Result {
                let scene = try PlanScene.decode(monitor.scene(viewJson: json))
                // The heat picture is made here, so drawing does not wait.
                _ = HeatPicture.image(for: scene)
                return scene
            }
            await MainActor.run {
                guard gen == self.generation else { return }
                switch result {
                case .success(let s):
                    done(s)
                    self.error = nil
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
            NSWorkspace.shared.open(url)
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
        guard let monitor else { throw MonitorError.Failed(message: "The app is still starting. Try again in a moment.") }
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

    private func snapshot(_ scene: PlanScene, to path: String, tries: Int = 0) {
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
