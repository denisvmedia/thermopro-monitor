import ImageIO
import SwiftUI

// How each room feels, as web/index.html draws it (faceSVG, drawComfort,
// drawCard): a face in a ring of three parts, and the card with the values
// and the tips. The core decides everything; this only draws it.

/// What the person opened: a room's card or the tips of the whole home.
enum ComfortCard: Hashable, Identifiable {
    case room(String)
    case home
    case outdoor
    var id: Self { self }
}

extension Feeling {
    /// The page's colors for data: the badge is dark in both appearances.
    var color: Color {
        switch level {
        case "good": Color(hex: "#6fe0b0")
        case "fair": Color(hex: "#ffcf5a")
        case "poor": Color(hex: "#ff5d6c")
        default: Color(hex: "#8ea3bd")
        }
    }

    /// The same for text on the system's background.
    var ink: Color {
        switch level {
        case "good": Palette.ok
        case "fair": Color.orange
        case "poor": Palette.bad
        default: .secondary
        }
    }
}

extension Factor {
    var color: Color {
        switch state {
        case "ok": Color(hex: "#6fe0b0")
        case "warn": Color(hex: "#ffcf5a")
        case "bad": Color(hex: "#ff5d6c")
        default: .white.opacity(0.28)
        }
    }

    var ink: Color {
        switch state {
        case "ok": Palette.ok
        case "warn": Color.orange
        case "bad": Palette.bad
        default: .secondary
        }
    }
}

/// The page's icon of an action, a value or a sensor as an SF Symbol.
func comfortSymbol(_ icon: String) -> String {
    switch icon {
    case "i-window": "window.vertical.open"
    case "i-flame": "flame.fill"
    case "i-cooler": "thermometer.low"
    case "i-snow": "snowflake"
    case "i-power": "power"
    case "i-shade": "blinds.vertical.closed"
    case "i-mist": "humidifier.fill"
    case "i-dry": "dehumidifier.fill"
    case "i-therm": "thermometer.medium"
    case "i-drop": "humidity.fill"
    case "i-co2": "carbon.dioxide.cloud.fill"
    case "i-cloud": "cloud.sun.fill"
    case "i-shirt": "tshirt.fill"
    case "i-coat": "jacket.fill"
    case "i-umbrella": "umbrella.fill"
    case "i-wind": "wind"
    case "i-sun": "sun.max.fill"
    case "i-bolt": "cloud.bolt.fill"
    case "i-bat": "battery.25percent"
    default: "lightbulb"
    }
}

/// The face in its ring, 22 units across.
struct ComfortFace: View {
    let comfort: any Feeling
    var size = 22.0

    var body: some View {
        Canvas { ctx, area in
            var c = ctx
            c.translateBy(x: area.width / 2, y: area.height / 2)
            c.scaleBy(x: area.width / 22, y: area.height / 22)
            c.fill(Path(ellipseIn: CGRect(x: -11, y: -11, width: 22, height: 22)), with: .color(Color(css: "rgba(10,16,26,.86)")))
            // A room's temperature, humidity and CO₂, clockwise from the left,
            // or the four parts of the weather.
            let parts = comfort.factors.count == 4 ? [(188.0, 262.0), (278, 352), (8, 82), (98, 172)] : [(158.0, 262.0), (278, 382), (38, 142)]
            for (factor, (from, to)) in zip(comfort.factors, parts) {
                var arc = Path()
                arc.addArc(center: .zero, radius: 8.6, startAngle: .degrees(from), endAngle: .degrees(to), clockwise: false)
                c.stroke(arc, with: .color(factor.color), style: StrokeStyle(lineWidth: 2.1, lineCap: .round))
            }
            var mouth = Path()
            switch comfort.level {
            case "good":
                mouth.move(to: CGPoint(x: -3.2, y: 1.5))
                mouth.addQuadCurve(to: CGPoint(x: 3.2, y: 1.5), control: CGPoint(x: 0, y: 5.2))
            case "fair":
                mouth.move(to: CGPoint(x: -2.8, y: 2.7))
                mouth.addLine(to: CGPoint(x: 2.8, y: 2.7))
            case "poor":
                mouth.move(to: CGPoint(x: -3.2, y: 4))
                mouth.addQuadCurve(to: CGPoint(x: 3.2, y: 4), control: CGPoint(x: 0, y: 0.5))
            default:
                mouth.move(to: CGPoint(x: 0, y: -3))
                mouth.addLine(to: CGPoint(x: 0, y: 3))
                mouth.move(to: CGPoint(x: -3, y: 0))
                mouth.addLine(to: CGPoint(x: 3, y: 0))
            }
            c.stroke(mouth, with: .color(comfort.color), style: StrokeStyle(lineWidth: 1.5, lineCap: .round))
            if comfort.level != "unknown" {
                for x in [-2.5, 2.5] {
                    c.fill(Path(ellipseIn: CGRect(x: x - 1.1, y: -2.9, width: 2.2, height: 2.2)), with: .color(comfort.color))
                }
            }
        }
        .frame(width: size, height: size)
        .opacity(comfort.level == "unknown" ? 0.75 : 1)
        .accessibilityHidden(true)
    }
}

/// A room's badge on the plan: the face, and the sign of the first tip.
struct ComfortBadge: View {
    let comfort: Comfort

    var body: some View {
        HStack(spacing: 0) {
            ComfortFace(comfort: comfort)
            if let tip = comfort.tips.first {
                Image(systemName: comfortSymbol(tip.icon))
                    .resizable().scaledToFit().fontWeight(.semibold)
                    .foregroundStyle(comfort.color)
                    .frame(width: 11, height: 11)
                    .padding(.trailing, 5)
            }
        }
        .background(Color(css: "rgba(10,16,26,.86)"), in: Capsule())
        .contentShape(Capsule())
        .help(comfort.title)
    }
}

/// The card of a room, or the tips of the whole home.
struct ComfortDetails: View {
    let scene: PlanScene
    let card: ComfortCard

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            switch card {
            case .home:
                Text("Tips for now").font(.headline)
                if scene.tips.tips.isEmpty {
                    Text("Nothing to do: every room with a sensor is comfortable.").font(.callout).foregroundStyle(.secondary)
                }
                ForEach(scene.tips.tips) { TipRow(tip: $0) }
                needs(scene.tips.needs)
            case .room(let id):
                if let room = scene.rooms.first(where: { $0.id == id }), let comfort = room.comfort {
                    HStack(spacing: 12) {
                        ComfortFace(comfort: comfort, size: 46)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(room.name).font(.headline)
                            Text(comfort.title).font(.callout.weight(.semibold)).foregroundStyle(comfort.ink)
                        }
                    }
                    .accessibilityElement(children: .combine)
                    if comfort.level != "unknown" {
                        ForEach(comfort.factors) { FactorRow(factor: $0) }
                    }
                    if !comfort.tips.isEmpty {
                        heading("What to do")
                        ForEach(comfort.tips) { TipRow(tip: $0) }
                    }
                    needs(comfort.needs)
                } else {
                    Text("This room is no longer on the plan.").foregroundStyle(.secondary)
                }
            case .outdoor:
                if let outdoor = scene.outdoor {
                    HStack(spacing: 12) {
                        ComfortFace(comfort: outdoor, size: 46)
                        VStack(alignment: .leading, spacing: 1) {
                            Text("Outside").font(.headline)
                            Text(outdoor.title).font(.callout.weight(.semibold)).foregroundStyle(outdoor.ink)
                        }
                    }
                    .accessibilityElement(children: .combine)
                    ForEach(outdoor.factors) { FactorRow(factor: $0) }
                    if !outdoor.wear.isEmpty {
                        heading("What to wear")
                        if let figure = outdoor.figure { FigureView(name: figure) }
                        ForEach(outdoor.wear) { TipRow(tip: $0, word: "careful") }
                    }
                    Text(outdoor.note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    if let credit = outdoor.credit {
                        VStack(alignment: .leading, spacing: 2) {
                            source(credit.text, credit.link)
                            source(credit.license, credit.licenseLink)
                        }
                        .font(.caption)
                    }
                } else {
                    Text("There is no forecast now.").foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The credit of the weather data, as its license asks.
    @ViewBuilder private func source(_ text: String, _ link: String) -> some View {
        if let url = URL(string: link), url.scheme == "https" { Link(text, destination: url) } else { Text(text).foregroundStyle(.secondary) }
    }

    private func heading(_ text: String) -> some View {
        Text(text).font(.caption.weight(.semibold)).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
    }

    @ViewBuilder private func needs(_ needs: [Need]) -> some View {
        if !needs.isEmpty {
            heading("To know more")
            ForEach(needs) { need in
                AdviceRow(symbol: comfortSymbol(need.icon), color: .secondary, title: need.title, rooms: need.rooms, text: need.text)
                    .padding(10)
                    .background { RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(.quaternary, style: StrokeStyle(lineWidth: 1, dash: [4, 3])) }
            }
        }
    }
}

/// A value with its bar: the green part is what is fine.
struct FactorRow: View {
    let factor: Factor

    var body: some View {
        VStack(spacing: 5) {
            HStack(spacing: 8) {
                Image(systemName: comfortSymbol(factor.icon)).foregroundStyle(.secondary).frame(width: 20)
                Text(factor.name).foregroundStyle(.secondary)
                Spacer(minLength: 4)
                Text(factor.value).fontWeight(.semibold).monospacedDigit()
                Text(factor.feel).fontWeight(.semibold).foregroundStyle(factor.ink).frame(minWidth: 66, alignment: .trailing)
            }
            .font(.callout)
            GeometryReader { geo in
                let w = geo.size.width
                Capsule().fill(.quaternary)
                Capsule().fill(Palette.ok.opacity(0.45))
                    .frame(width: w * (factor.to - factor.from) / 100)
                    .offset(x: w * factor.from / 100)
                if let mark = factor.mark {
                    Capsule().fill(factor.ink)
                        .frame(width: 4, height: 11)
                        .offset(x: min(max(w * mark / 100 - 2, 0), w - 4), y: -3)
                }
            }
            .frame(height: 5)
            .padding(.leading, 28)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(factor.name)
        .accessibilityValue("\(factor.value), \(factor.feel)")
    }
}

/// The picture in a box of its own, above the advice.
struct FigureView: View {
    let name: String

    var body: some View {
        FigurePicture(name: name).frame(width: 150)
            .padding(EdgeInsets(top: 10, leading: 10, bottom: 8, trailing: 10))
            .frame(maxWidth: .infinity)
            .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

/// A girl and a boy dressed for the weather. The advice next to it says the
/// same, so a screen reader leaves it out.
struct FigurePicture: View {
    let name: String
    /// The last one: the card is drawn again with every reading.
    @MainActor private static var last: (name: String, picture: CGImage)?

    var body: some View {
        if let picture {
            // As high as its width asks for, also where the height is short.
            Image(decorative: picture, scale: 1).resizable().scaledToFit().fixedSize(horizontal: false, vertical: true)
                .accessibilityHidden(true)
        }
    }

    /// Without UIKit and AppKit: the widgets have this file too.
    private var picture: CGImage? {
        if let last = Self.last, last.name == name { return last.picture }
        guard let data = figurePicture(name: name),
              let source = CGImageSourceCreateWithData(data as CFData, nil),
              let picture = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else { return nil }
        Self.last = (name, picture)
        return picture
    }
}

struct TipRow: View {
    let tip: Tip
    /// What an urgent one says.
    var word = "now"

    var body: some View {
        AdviceRow(symbol: comfortSymbol(tip.icon), color: tip.warm ? Palette.warm : Palette.cool, title: tip.title, rooms: tip.rooms, text: tip.text, urgent: tip.urgent ? word : nil)
            .padding(10)
            .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

private struct AdviceRow: View {
    let symbol: String
    let color: Color
    let title: String
    let rooms: [String]?
    let text: String
    var urgent: String?

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: symbol)
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(color)
                .frame(width: 32, height: 32)
                .background(color.opacity(0.16), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 1) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(title).font(.callout.weight(.semibold))
                    if let urgent { Text(urgent).font(.caption.weight(.bold)).foregroundStyle(Palette.bad) }
                }
                if let rooms, !rooms.isEmpty { Text(rooms.joined(separator: ", ")).font(.caption.weight(.semibold)) }
                if !text.isEmpty { Text(text).font(.caption).foregroundStyle(.secondary) }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
    }
}

/// How the chosen room feels and what to do, in its panel. A tap opens the
/// card.
struct ComfortSummary: View {
    let scene: PlanScene
    let room: String
    let comfort: Comfort
    @State private var open: ComfortCard?

    var body: some View {
        VStack(spacing: 8) {
            Button { open = .room(room) } label: {
                HStack(spacing: 10) {
                    ComfortFace(comfort: comfort, size: 34)
                    Text(comfort.title).font(.body.weight(.semibold)).foregroundStyle(comfort.ink)
                    Spacer(minLength: 4)
                    Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary).accessibilityHidden(true)
                }
                .padding(8)
                .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint("Shows how the room feels")
            .popover(isPresented: $open.shows(.room(room))) { ComfortPopover(scene: scene, card: .room(room)) }
            ForEach(comfort.tips) { TipRow(tip: $0) }
        }
    }
}

/// The card in a popover; on a phone the system shows it as a sheet.
struct ComfortPopover: View {
    let scene: PlanScene
    let card: ComfortCard

    var body: some View {
        #if os(macOS)
        // As high as it needs, and it scrolls when that is too much.
        ViewThatFits(in: .vertical) {
            ComfortDetails(scene: scene, card: card).padding(16)
            ScrollView { ComfortDetails(scene: scene, card: card).padding(16) }
        }
        .frame(width: 340)
        .frame(maxHeight: 640)
        #else
        ScrollView { ComfortDetails(scene: scene, card: card).padding(20) }
            .frame(idealWidth: 380, idealHeight: 520)
            .presentationDetents([.medium, .large])
            .presentationDragIndicator(.visible)
        #endif
    }
}

extension Binding where Value == ComfortCard? {
    /// Whether this card is the open one.
    func shows(_ card: ComfortCard) -> Binding<Bool> {
        Binding<Bool> { wrappedValue == card } set: { open in
            if open { wrappedValue = card } else if wrappedValue == card { wrappedValue = nil }
        }
    }
}
