import SwiftUI

extension View {
    /// A card for the plan and the charts. In the light appearance it is a
    /// white sheet with a hairline border and light grid lines, in the
    /// dark one a slate a little lighter than the window.
    func graphite() -> some View { modifier(Slate()) }
}

struct Slate: ViewModifier {
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        let dark = scheme == .dark
        let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
        content
            .padding(14)
            // A frosted sheet, as on the system's own panels: the material
            // lets a little of what is behind show through, and a tint
            // keeps the plan and the charts on a calm, even ground.
            .background(
                dark
                    ? AnyShapeStyle(LinearGradient(colors: [Color(red: 0.20, green: 0.21, blue: 0.235).opacity(0.55), Color(red: 0.165, green: 0.175, blue: 0.195).opacity(0.55)], startPoint: .top, endPoint: .bottom))
                    : AnyShapeStyle(Color.white.opacity(0.55)),
                in: shape
            )
            .background(.regularMaterial, in: shape)
            .overlay(shape.stroke(dark ? .white.opacity(0.1) : .black.opacity(0.08), lineWidth: 1))
            .shadow(color: .black.opacity(dark ? 0 : 0.05), radius: 6, y: 2)
    }
}
