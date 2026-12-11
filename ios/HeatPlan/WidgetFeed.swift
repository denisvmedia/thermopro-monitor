import WidgetKit

extension Store {
    /// Leaves the readings of now for the widgets: at most once a minute,
    /// at once when something about them was changed, and when the app goes
    /// to the background. The example home is not for them.
    func tellWidgets(now: Bool = false) async {
        guard let monitor, !demo, WidgetData.folder != nil else { return }
        let server = source == .server ? serverURL : nil, fahrenheit = degrees == .fahrenheit
        let key = "\(full) \(server ?? "") \(fahrenheit)"
        guard now || key != widgetsKey || Date.now.timeIntervalSince(widgetsTold) >= 60 else { return }
        (widgetsKey, widgetsTold) = (key, .now)
        guard full else {
            WidgetData.locked(fahrenheit: fahrenheit).save()
            return WidgetCenter.shared.reloadAllTimelines()
        }
        let data = await Task.detached { try? WidgetData.read(monitor, server: server, fahrenheit: fahrenheit) }.value
        // The source may have changed meanwhile.
        guard let data, self.monitor === monitor, full, !data.seen.isEmpty else { return }
        data.save()
        WidgetCenter.shared.reloadAllTimelines()
    }

    /// After a reset nothing of the old readings stays on the home screen.
    func forgetWidgets() {
        WidgetData.remove()
        widgetsTold = .distantPast
        WidgetCenter.shared.reloadAllTimelines()
    }
}
