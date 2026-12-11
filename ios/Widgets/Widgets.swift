import AppIntents
import SwiftUI
import WidgetKit

@main
struct HeatPlanWidgets: WidgetBundle {
    var body: some Widget {
        RoomWidget()
        PlanWidget()
        LockWidget()
    }
}

struct ReadingEntry: TimelineEntry {
    let date: Date
    let state: WidgetState?
    var sensor: String?
    var locked = false
}

/// The readings the app left, or a server's newer ones.
enum Readings {
    static func now() async -> WidgetData? {
        guard let kept = WidgetData.load() else { return nil }
        guard let url = kept.server else { return kept }
        // A server out of reach leaves the old readings with their time.
        return await Task.detached {
            (try? WidgetData.read(Monitor.server(url: url), server: url, fahrenheit: kept.fahrenheit)) ?? kept
        }.value
    }

    /// For the gallery, where people choose a widget: their own readings,
    /// or the example home's.
    static func preview() async -> WidgetState? {
        if let kept = WidgetState(WidgetData.load()) { return kept }
        guard let url = Bundle.main.url(forResource: "example", withExtension: "json"), let json = try? String(contentsOf: url, encoding: .utf8),
              let scene = try? PlanScene.decode(json) else { return nil }
        let now = Date.now.timeIntervalSince1970
        return WidgetState(WidgetData(scene: json, seen: Dictionary(scene.pins.map { ($0.sensor, now) }, uniquingKeysWith: max), server: nil, fahrenheit: false))
    }

    /// The same readings again when they become old and when the day is
    /// over, because their time is then written another way.
    static func timeline(_ sensor: String? = nil) async -> WidgetKit.Timeline<ReadingEntry> {
        let data = await now(), state = WidgetState(data), start = Date.now
        var dates = [start]
        if let state {
            let heard = sensor.map { state.seen[$0] } ?? state.heard
            if let heard { dates.append(heard.addingTimeInterval(HeardAt.old + 1)) }
            if let day = Calendar.current.nextDate(after: start, matching: DateComponents(hour: 0, minute: 0), matchingPolicy: .nextTime) { dates.append(day) }
        }
        let entries = dates.filter { $0 >= start }.sorted().map { ReadingEntry(date: $0, state: state, sensor: sensor, locked: data?.full == false) }
        // Without a server only the app has news, and it says so itself.
        return WidgetKit.Timeline(entries: entries, policy: data?.server == nil ? .never : .after(start.addingTimeInterval(30 * 60)))
    }
}

struct PlainProvider: TimelineProvider {
    func placeholder(in context: Context) -> ReadingEntry { ReadingEntry(date: .now, state: nil) }

    func getSnapshot(in context: Context, completion: @escaping @Sendable (ReadingEntry) -> Void) {
        Task { completion(ReadingEntry(date: .now, state: await Readings.preview())) }
    }

    func getTimeline(in context: Context, completion: @escaping @Sendable (WidgetKit.Timeline<ReadingEntry>) -> Void) {
        Task { completion(await Readings.timeline()) }
    }
}

// MARK: One room

struct Thermometer: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Room"
    static let defaultQuery = ThermometerQuery()
    /// The inside average is no thermometer, so its ID is none.
    static let inside = Thermometer(id: "", name: "Inside, average")

    let id: String
    let name: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(name)") }
}

struct ThermometerQuery: EntityQuery {
    private var all: [Thermometer] {
        [.inside] + (WidgetState(WidgetData.load())?.thermometers ?? []).map { Thermometer(id: $0.id, name: $0.name) }
    }

    /// One that is gone for now keeps its place in the widget.
    func entities(for ids: [String]) async throws -> [Thermometer] {
        let known = all
        return ids.map { id in known.first { $0.id == id } ?? Thermometer(id: id, name: id) }
    }

    func suggestedEntities() async throws -> [Thermometer] { all }
    func defaultResult() async -> Thermometer? { .inside }
}

struct ChooseRoom: WidgetConfigurationIntent {
    static let title: LocalizedStringResource = "Choose a room"
    @Parameter(title: "Room") var room: Thermometer?
    var sensor: String? { room.flatMap { $0.id.isEmpty ? nil : $0.id } }
}

struct RoomProvider: AppIntentTimelineProvider {
    func placeholder(in context: Context) -> ReadingEntry { ReadingEntry(date: .now, state: nil) }
    func snapshot(for intent: ChooseRoom, in context: Context) async -> ReadingEntry {
        ReadingEntry(date: .now, state: await Readings.preview(), sensor: intent.sensor)
    }
    func timeline(for intent: ChooseRoom, in context: Context) async -> WidgetKit.Timeline<ReadingEntry> { await Readings.timeline(intent.sensor) }
}

struct RoomWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "room", intent: ChooseRoom.self, provider: RoomProvider()) { e in
            RoomContent(state: e.state, sensor: e.sensor, now: e.date, locked: e.locked)
                .containerBackground(.background, for: .widget)
                .widgetURL(WidgetLink.url(e.sensor))
        }
        .configurationDisplayName("Room")
        .description("The temperature and humidity of one room, and when they were heard.")
        .supportedFamilies([.systemSmall])
    }
}

// MARK: The plan

struct PlanWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "plan", provider: PlainProvider()) { e in
            PlanContent(state: e.state, now: e.date, locked: e.locked)
                .containerBackground(.background, for: .widget)
                .widgetURL(WidgetLink.url(nil))
        }
        .configurationDisplayName("Floor plan")
        .description("Your home as a heat map.")
        .supportedFamilies([.systemMedium])
    }
}

// MARK: The lock screen

struct LockWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "lock", provider: PlainProvider()) { e in
            LockWidgetView(entry: e)
                .containerBackground(.clear, for: .widget)
                .widgetURL(WidgetLink.url(nil))
        }
        .configurationDisplayName("Inside and outside")
        .description("The average inside and the temperature outside.")
        .supportedFamilies([.accessoryRectangular, .accessoryCircular, .accessoryInline])
    }
}

private struct LockWidgetView: View {
    let entry: ReadingEntry
    @Environment(\.widgetFamily) private var family

    var body: some View {
        switch family {
        case .accessoryInline: LockContent(state: entry.state, now: entry.date, shape: .line, locked: entry.locked)
        case .accessoryCircular:
            ZStack {
                AccessoryWidgetBackground()
                LockContent(state: entry.state, now: entry.date, shape: .circle, locked: entry.locked).padding(4)
            }
        default: LockContent(state: entry.state, now: entry.date, shape: .rectangle, locked: entry.locked)
        }
    }
}
