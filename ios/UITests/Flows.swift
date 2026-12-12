import StoreKit
import StoreKitTest
import XCTest

/// The app as a person uses it, in a simulator. It has no Bluetooth there,
/// so the readings are the example home's.
@MainActor
final class Flows: XCTestCase {
    private let app = XCUIApplication()

    override func setUp() async throws {
        continueAfterFailure = false
        await MainActor.run { XCUIDevice.shared.orientation = .portrait }
    }

    override func tearDown() async throws {
        await MainActor.run { XCUIDevice.shared.orientation = .portrait }
    }

    private func wait(_ e: XCUIElement, _ what: String, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(e.waitForExistence(timeout: 60), "missing: \(what)", file: file, line: line)
    }

    private func button(_ start: String) -> XCUIElement {
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", start)).firstMatch
    }

    /// Scrolls a form until it has the row: rows out of view do not exist.
    private func find(_ e: XCUIElement, _ what: String, file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        _ = e.waitForExistence(timeout: 5)
        for _ in 0..<6 where !e.exists || !e.isHittable { app.swipeUp() }
        XCTAssertTrue(e.exists, "missing: \(what)", file: file, line: line)
        return e
    }

    /// From the welcome to the example, a room, its large chart and back.
    func testExample() throws {
        app.launch()
        wait(button("Look at an example"), "the welcome")
        button("Look at an example").tap()
        wait(app.staticTexts["Example flat"], "the plan")

        // A moment in the past, and back.
        let time = app.descendants(matching: .any)["Time on the plan"].firstMatch
        wait(time, "the timeline")
        time.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.5)).tap()
        let back = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Back to now'")).firstMatch
        wait(back, "the way back to now")
        back.tap()
        wait(app.staticTexts["Now"], "now")

        // Closer to the plan, along it, and back to all of it.
        let middle = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.42))
        app.pinch(withScale: 2.5, velocity: 2)
        let whole = app.buttons["Show the whole plan"]
        wait(whole, "the plan up close")
        middle.press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.36)))
        try picture("\(UIDevice.current.userInterfaceIdiom == .pad ? "pad" : "phone")-zoomed")
        XCTAssertFalse(app.buttons["Back to the list"].exists, "a drag chooses no room")
        whole.tap()
        XCTAssertTrue(whole.waitForNonExistence(timeout: 10), "the whole plan again")

        // "Kitchen, Battery 100%, …" is the row; "Kitchen (9C0D): …" is the
        // pin as VoiceOver has it, which is not where it is drawn.
        let row = button("Kitchen,")
        wait(row, "the kitchen in the list")
        row.tap()
        let large = app.buttons["Show the chart large"]
        wait(large, "the kitchen's chart")
        let low = app.coordinate(withNormalizedOffset: CGVector(dx: 0.75, dy: 0.9))
        if !large.isHittable { low.press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.75, dy: 0.6))) }
        large.tap()
        wait(app.buttons["Done"], "the large chart")
        app.buttons["Week"].firstMatch.tap()
        let plot = app.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.4))
        plot.press(forDuration: 0.4, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.7, dy: 0.4)))
        app.pinch(withScale: 2, velocity: 2)
        // The small chart under this one has the same button.
        wait(app.buttons["Reset"].firstMatch, "the zoomed chart")
        let reset = app.buttons.matching(identifier: "Reset").allElementsBoundByIndex.first { $0.isHittable }
        try XCTUnwrap(reset, "a button to tap").tap()
        app.buttons["Done"].tap()
        wait(app.buttons["Back to the list"], "the kitchen again")
        app.buttons["Back to the list"].tap()

        app.buttons["Settings"].tap()
        find(app.staticTexts["About HeatPlan"], "the settings").tap()
        wait(app.staticTexts["Open source components"], "the licenses")
        app.navigationBars.buttons.element(boundBy: 0).tap()
        app.buttons["Done"].tap()
        wait(app.buttons["Leave"], "the way out of the example")
        app.buttons["Leave"].tap()
        wait(button("Draw your floor plan"), "the welcome again")
    }

    /// The example is left and opened again while a plan is still being
    /// made, as on a phone with a long history.
    func testExampleWhileThePlanIsMade() throws {
        app.launchArguments = ["-slowPlan", "5"]
        app.launch()
        wait(button("Look at an example"), "the welcome")
        button("Look at an example").tap()
        wait(app.buttons["Leave"], "the way out of the example")
        // Its readings are there at once, and then the plan is being made.
        Thread.sleep(forTimeInterval: 3)
        app.buttons["Leave"].tap()
        wait(button("Look at an example"), "the welcome again")
        button("Look at an example").tap()
        wait(app.descendants(matching: .any)["Time on the plan"].firstMatch, "the plan")
    }

    /// The room's panel: one line, half of the screen, all of it.
    func testPanelSizes() throws {
        try XCTSkipIf(UIDevice.current.userInterfaceIdiom == .pad, "beside the list on an iPad")
        open("room", turned: false)
        let panel = app.descendants(matching: .any)["Size of the panel"].firstMatch
        wait(panel, "the panel")
        XCTAssertEqual(panel.value as? String, "Half of the screen")
        let top = { panel.coordinate(withNormalizedOffset: CGVector(dx: 0.4, dy: 0.5)) }
        let up = app.coordinate(withNormalizedOffset: CGVector(dx: 0.4, dy: 0.08))
        let down = app.coordinate(withNormalizedOffset: CGVector(dx: 0.4, dy: 0.97))

        top().press(forDuration: 0.05, thenDragTo: up)
        wait(app.buttons["Show the chart large"], "the chart")
        XCTAssertEqual(panel.value as? String, "The whole screen")
        try picture("phone-panel-full")

        top().press(forDuration: 0.05, thenDragTo: down)
        XCTAssertTrue(app.buttons["Show the chart large"].waitForNonExistence(timeout: 10), "one line has no chart")
        XCTAssertEqual(panel.value as? String, "Readings only")
        wait(app.buttons["Play the period"], "the timeline under the whole plan")
        try picture("phone-panel-small")

        top().tap()
        wait(app.buttons["Show the chart large"], "half of the screen again")
        XCTAssertEqual(panel.value as? String, "Half of the screen")
    }

    /// The purchase opens what was closed, and a refund closes it again.
    func testPurchase() async throws {
        let session = try SKTestSession(configurationFileNamed: "HeatPlan")
        session.resetToDefaultState()
        session.clearTransactions()
        session.disableDialogs = true
        defer { session.clearTransactions() }

        app.launch()
        // After another test the welcome may be over already.
        if button("Not now").waitForExistence(timeout: 20) { button("Not now").tap() }
        wait(app.buttons["Settings"], "the app")
        app.buttons["Settings"].tap()
        find(button("Full version"), "the way to the full version").tap()
        // The test store may need a moment, or not work on a build machine
        // at all. Then this test cannot say anything about the app.
        let again = app.buttons["Try again"]
        for _ in 0..<4 where !button("Buy for").waitForExistence(timeout: 10) {
            if !again.exists { app.swipeUp() }
            if again.exists { again.tap() }
        }
        if !button("Buy for").exists {
            let here = try? await Product.products(for: ["uk.vojt.denis.thermopro_monitor.full"])
            try XCTSkipIf(here?.isEmpty ?? true, "the test store of this Xcode does not answer")
        }
        _ = find(button("Buy for"), "the price")
        try picture("\(UIDevice.current.userInterfaceIdiom == .pad ? "pad" : "phone")-buy")
        button("Buy for").tap()
        let thanks = app.staticTexts["You have the full version. Thank you!"]
        if !thanks.waitForExistence(timeout: 60) {
            // Xcode 26 on the build machine shows the price, but completes
            // no purchase and gives no answer.
            try XCTSkipIf(session.allTransactions().isEmpty && !app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'App Store'")).firstMatch.exists,
                          "the test store of this Xcode completes no purchase")
        }
        wait(thanks, "the full version")
        app.navigationBars.buttons.element(boundBy: 0).tap()
        let purchased = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Purchased' OR value CONTAINS 'Purchased'")).firstMatch
        wait(purchased, "the purchase in the settings")

        let bought = try XCTUnwrap(session.allTransactions().first)
        try session.refundTransaction(identifier: bought.identifier)
        wait(button("Full version"), "the free version after a refund")
        XCTAssertFalse(purchased.exists)
    }

    func testServerCapabilities() throws {
        guard let withAC = ProcessInfo.processInfo.environment["HEATPLAN_WITH_AC"],
              let withoutAC = ProcessInfo.processInfo.environment["HEATPLAN_WITHOUT_AC"] else {
            throw XCTSkip("Run with the demo servers from ios/scripts/screenshots.sh")
        }

        let unit = app.buttons.matching(NSPredicate(format: "label CONTAINS %@ AND label ENDSWITH %@",
                                                   "Living room", "On")).firstMatch
        open("home", turned: false, ["-source", "server", "-serverURL", withoutAC])
        wait(app.staticTexts["Example flat"], "the server's plan")
        XCTAssertFalse(unit.exists)
        XCTAssertFalse(app.buttons["Raise the target"].exists)
        XCTAssertFalse(app.buttons["Sign in…"].exists)

        open("home", turned: false, ["-source", "server", "-serverURL", withAC])
        wait(app.staticTexts["Example flat"], "the server's plan")
        find(unit, "the air conditioner in the list").tap()
        wait(app.buttons["Raise the target"], "the server's air conditioner controls")
        XCTAssertTrue(app.buttons["Raise the target"].isEnabled)
        XCTAssertTrue(app.staticTexts["Mode"].exists)
        XCTAssertTrue(app.staticTexts["Fan"].exists)
    }

    func testServerChecksAddressAndReturnsToBluetooth() throws {
        guard let withAC = ProcessInfo.processInfo.environment["HEATPLAN_WITH_AC"],
              let withoutAC = ProcessInfo.processInfo.environment["HEATPLAN_WITHOUT_AC"] else {
            throw XCTSkip("Run with the demo servers from ios/scripts/screenshots.sh")
        }
        open("home", turned: false, ["-source", "server", "-serverURL", withoutAC])
        wait(app.staticTexts["Example flat"], "the server's plan")
        app.buttons["Settings"].tap()
        find(app.staticTexts["Advanced"], "the advanced settings").tap()
        let address = app.textFields.firstMatch
        wait(address, "the current server address")

        func connect(_ url: String) throws {
            let previous = try XCTUnwrap(address.value as? String)
            address.tap()
            address.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: previous.count) + url + "\n")
        }

        try connect("http://127.0.0.1:1")
        wait(app.buttons["Open Settings"], "the recovery action for a failed connection")
        wait(app.staticTexts["The app still reads \(withoutAC)."], "the previous server is kept")

        try connect(withAC)
        let connected = app.staticTexts.containing(NSPredicate(format: "label CONTAINS %@", "1 air conditioner")).firstMatch
        wait(connected, "the verified new server")
        let device = UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone"
        let bluetooth = app.descendants(matching: .any)["This \(device)'s Bluetooth"].firstMatch
        find(bluetooth, "the Bluetooth source").tap()
        XCTAssertTrue(address.waitForNonExistence(timeout: 10), "the app switched to Bluetooth")
    }

    func testCopyAndPasteConfig() {
        let config = """
        {
          "title": "Clipboard test",
          "plan": {
            "view_box": [0, 0, 100, 100],
            "outline": [[0, 0], [100, 0], [100, 100], [0, 100]],
            "rooms": [{"id": "test", "name": "Test room", "points": [[0, 0], [100, 0], [100, 100], [0, 100]]}]
          },
          "sensors": {"A1B2": {"name": "Test sensor", "room": "test", "x": 50, "y": 50}}
        }
        """
        app.launchArguments = ["-picture", "editor", "-pictureConfig", Data(config.utf8).base64EncodedString()]
        app.launch()

        wait(app.buttons["Use plan"], "the editor")
        app.buttons["More"].tap()
        app.buttons["Copy Config"].tap()
        app.buttons["More"].tap()
        app.buttons["Paste a config"].tap()
        wait(app.staticTexts.containing(NSPredicate(format: "label BEGINSWITH '1 room and 1 thermometer.'")).firstMatch,
             "a preview of the copied plan")
        app.buttons["Use it"].tap()
        wait(app.buttons["Use plan"], "the editor with the pasted plan")
        XCTAssertFalse(app.buttons["Use it"].exists)
    }

    /// Draws a plan, keeps it, finds it again, and starts over.
    func testPlanAndReset() {
        app.launch()
        wait(button("Draw your floor plan"), "the welcome")
        button("Draw your floor plan").tap()
        wait(app.buttons["Use plan"], "the editor")
        app.buttons["Draw room"].tap()
        let plan = app.descendants(matching: .any)["Floor plan"].firstMatch
        wait(plan, "the drawing")
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.25, dy: 0.32))
            .press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.45, dy: 0.45)))
        XCTAssertTrue(app.buttons["Undo"].isEnabled, "a drawn room can be undone")
        app.buttons["Undo"].tap()
        XCTAssertTrue(app.buttons["Redo"].isEnabled, "and drawn again")
        app.buttons["Redo"].tap()
        app.buttons["Use plan"].tap()
        wait(app.buttons["Settings"], "the app with the plan")

        // It survives a start.
        app.terminate()
        app.launch()
        wait(app.buttons["Settings"], "the app, without the welcome")
        app.buttons["Settings"].tap()
        wait(button("Send your plan"), "the kept plan")

        find(app.staticTexts["Advanced"], "the advanced settings").tap()
        let reset = app.buttons["Reset everything…"]
        wait(reset, "the reset")
        if !reset.isHittable { app.swipeUp() }
        reset.tap()
        wait(app.buttons["Reset"], "the question before it")
        app.buttons["Reset"].tap()
        wait(button("Draw your floor plan"), "the welcome, as new")
    }

    /// On its side, everything must still be on the screen.
    func testLandscape() throws {
        let pad = UIDevice.current.userInterfaceIdiom == .pad
        let kind = pad ? "pad" : "phone"
        open("home", turned: true)
        wait(app.buttons["Play the period"], "the timeline")
        onScreen(app.buttons["Play the period"], "the timeline")
        onScreen(app.buttons["Settings"], "the settings")
        try picture("\(kind)-landscape")

        open("room", turned: true, ["-appearance", "dark"])
        wait(app.buttons["Back to the list"], "the room")
        onScreen(app.buttons["Back to the list"], "the way back")
        try picture("\(kind)-room-landscape-dark")

        open("chart", turned: true)
        wait(app.buttons["Done"], "the chart")
        onScreen(app.buttons["Done"], "the way out of the chart")
        try picture("\(kind)-chart-landscape")

        open("editor", turned: true, ["-pictureConfig", ProcessInfo.processInfo.environment["CONFIG"] ?? ""])
        wait(app.buttons["Use plan"], "the editor")
        onScreen(app.buttons["Use plan"], "keeping the plan")
        onScreen(app.buttons["Undo"], "the tools")
        try picture("\(kind)-editor-landscape")
    }

    private func open(_ screen: String, turned: Bool, _ more: [String] = []) {
        app.terminate()
        // The same scale on every machine, whatever its region.
        app.launchArguments = ["-picture", screen, "-degrees", "celsius"] + more
        app.launch()
        XCUIDevice.shared.orientation = turned ? .landscapeLeft : .portrait
        Thread.sleep(forTimeInterval: screen == "chart" ? 10 : 6)
    }

    private func onScreen(_ e: XCUIElement, _ what: String, file: StaticString = #filePath, line: UInt = #line) {
        let window = app.windows.firstMatch.frame
        XCTAssertGreaterThan(window.width, window.height, "the device is on its side", file: file, line: line)
        XCTAssertTrue(window.contains(e.frame), "off the screen: \(what), \(e.frame) in \(window)", file: file, line: line)
        XCTAssertTrue(e.isHittable, "covered: \(what)", file: file, line: line)
    }

    /// Writes the screen, upright, where the script wants it.
    private func picture(_ name: String) throws {
        guard let folder = ProcessInfo.processInfo.environment["PICTURES"] else { return }
        let shot = XCUIScreen.main.screenshot().image
        let format = UIGraphicsImageRendererFormat()
        format.scale = shot.scale
        format.opaque = true
        let png = UIGraphicsImageRenderer(size: shot.size, format: format).pngData { _ in shot.draw(at: .zero) }
        try png.write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(name).png"))
    }
}
