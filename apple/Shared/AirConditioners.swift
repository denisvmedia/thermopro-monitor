import Foundation
import Observation

/// The air conditioners as the core gives them: the API's `/api/ac` with
/// the server's `control`. It is an optional part: without an air
/// conditioner service `enabled` is false and the app shows nothing of it.
struct AcState: Decodable {
    let enabled: Bool
    let connected: Bool?
    let control: String?
    let units: [AcUnit]
    /// With `control` sign-in: the server's sign-in page, and whether this
    /// app is signed in.
    let signIn: String?
    let signedIn: Bool?

    /// Whether a change is allowed from this app.
    var canChange: Bool { control == "open" || (control == "sign-in" && signedIn == true) }

    enum CodingKeys: String, CodingKey {
        case enabled, connected, control, units
        case signIn = "sign_in"
        case signedIn = "signed_in"
    }
}

struct AcUnit: Decodable, Identifiable {
    var id: String { name }
    let name: String
    var status: String?
    var temperature: Double?
    var mode: String?
    var fanMode: String?
    let indoorTemperature: Double?
    let outdoorTemperature: Double?
    let energyWh: Double?
    let supported: Supported?
    let pending: [String]?

    struct Supported: Decodable {
        let mode: [String]?
        let fanMode: [String]?
    }

    var on: Bool { status == "ON" }

    enum CodingKeys: String, CodingKey {
        case name, status, temperature, mode, supported, pending
        case fanMode = "fan_mode"
        case indoorTemperature = "indoor_temperature"
        case outdoorTemperature = "outdoor_temperature"
        case energyWh = "energy_wh"
    }
}

extension AcUnit.Supported {
    enum CodingKeys: String, CodingKey {
        case mode
        case fanMode = "fan_mode"
    }
}

/// A change the person made, as the API takes it. Fields left nil are not
/// sent.
struct AcCommand: Encodable {
    var status: String?
    var temperature: Double?
    var mode: String?
    var fanMode: String?

    enum CodingKeys: String, CodingKey {
        case status, temperature, mode
        case fanMode = "fan_mode"
    }

    var isEmpty: Bool { status == nil && temperature == nil && mode == nil && fanMode == nil }

    /// Adds the later change on top of this one.
    mutating func merge(_ o: AcCommand) {
        status = o.status ?? status
        temperature = o.temperature ?? temperature
        mode = o.mode ?? mode
        fanMode = o.fanMode ?? fanMode
    }

    /// What of this change `sent` did not carry: taps that came while it ran.
    func minus(_ sent: AcCommand) -> AcCommand {
        AcCommand(status: status == sent.status ? nil : status,
                  temperature: temperature == sent.temperature ? nil : temperature,
                  mode: mode == sent.mode ? nil : mode,
                  fanMode: fanMode == sent.fanMode ? nil : fanMode)
    }

    func applied(to u: AcUnit) -> AcUnit {
        var u = u
        u.status = status ?? u.status
        u.temperature = temperature ?? u.temperature
        u.mode = mode ?? u.mode
        u.fanMode = fanMode ?? u.fanMode
        return u
    }
}
