import SwiftUI

/// The weather service that the person chose: its address and where home is.
/// The app has none of its own and suggests none. An address is kept only
/// after the person has read the notice and the service has answered.
@MainActor @Observable
final class WeatherChoice {
    static let guide = URL(string: "https://github.com/denisvmedia/thermopro-monitor/blob/main/docs/weather.md")!

    var url = "" { didSet { if url != oldValue { problem = nil } } }
    var home = "" { didSet { if home != oldValue { problem = nil } } }
    private(set) var problem: String?
    private(set) var checking = false
    @ObservationIgnored private var check: Task<Void, Never>?

    var filled: Bool { !url.trimmed.isEmpty && !home.trimmed.isEmpty }

    /// What is on screen is what the app uses.
    func inUse(_ store: Store) -> Bool { !store.weatherURL.isEmpty && url == store.weatherURL && home == store.weatherHome }

    func load(_ store: Store) { (url, home) = (store.weatherURL, store.weatherHome) }

    func turnOn(_ store: Store) {
        guard !checking, filled else { return }
        (url, home) = (url.trimmed, home.trimmed)
        problem = nil
        checking = true
        let (url, home) = (url, home)
        check = Task {
            let result = await Task.detached { Result { try checkWeather(url: url, home: home) } }.value
            // Stopped by the person: nothing was kept.
            guard !Task.isCancelled else { return }
            checking = false
            switch result {
            case .success: store.useWeather(url: url, home: home)
            case .failure(let e): problem = Store.text(e)
            }
        }
    }

    func turnOff(_ store: Store) {
        stop()
        store.useWeather(url: "", home: "")
        load(store)
    }

    func stop() {
        check?.cancel()
        check = nil
        checking = false
    }
}

private extension String {
    var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
}

/// The section's content in the settings of the Mac and of the phone.
struct WeatherSettings: View {
    let store: Store
    @State private var choice = WeatherChoice()

    var body: some View {
        Group {
            fields
            Link("How to choose a service", destination: WeatherChoice.guide)
        }
        .onAppear { choice.load(store) }
        .onDisappear { choice.stop() }
    }

    /// The page and the other devices of a server do not get an address from
    /// here: the config file of the server has its own.
    private var purpose: String {
        let what = "With a weather service HeatPlan shows how it is outside and what to wear."
        guard store.source == .server else { return "\(what) It works without a thermometer too." }
        if store.weatherURL.isEmpty, store.live?.outdoor != nil {
            return "\(what) Your server has one already. An address here replaces it on \(Platform.device)."
        }
        return "\(what) An address here works on \(Platform.device). For the web page and all devices, add it to the config file of your server."
    }

    @ViewBuilder private var fields: some View {
        @Bindable var choice = choice
        Text(purpose).font(.caption).foregroundStyle(.secondary)
        TextField("Service address", text: $choice.url, prompt: Text("https://"))
            #if os(iOS)
            .keyboardType(.URL)
            .textInputAutocapitalization(.never)
            #endif
            .autocorrectionDisabled()
            .disabled(choice.checking)
        TextField("Coordinates of home", text: $choice.home, prompt: Text("59.91, 10.75"))
            #if os(iOS)
            .keyboardType(.numbersAndPunctuation)
            #endif
            .autocorrectionDisabled()
            .disabled(choice.checking)
        if !choice.url.isEmpty {
            // The person reads it before the button that confirms it.
            Label {
                Text(weatherNotice(url: choice.url))
            } icon: {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            }
            .font(.callout)
            .fixedSize(horizontal: false, vertical: true)
        }
        if let problem = choice.problem {
            Text(problem).font(.callout).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true)
        }
        HStack {
            if choice.checking {
                ProgressView().controlSize(.small)
                Text("Asking the service…").foregroundStyle(.secondary)
                Spacer()
                Button("Cancel") { choice.stop() }
            } else {
                if choice.inUse(store) {
                    Label("On", systemImage: "checkmark.circle.fill").foregroundStyle(Palette.ok)
                }
                Spacer()
                if !store.weatherURL.isEmpty { Button("Turn off", role: .destructive) { choice.turnOff(store) } }
                if !choice.inUse(store) {
                    Button("Confirm and turn on") { choice.turnOn(store) }.disabled(!choice.filled)
                }
            }
        }
        #if os(iOS)
        // Two buttons in a row of a form on a phone are one otherwise.
        .buttonStyle(.borderless)
        #endif
    }
}
