import StoreKit
import SwiftUI

/// What the full version has, and the way to buy it.
struct FullVersionScreen: View {
    @Environment(Store.self) private var store
    @Environment(Purchase.self) private var purchase
    @Environment(\.purchase) private var action

    var body: some View {
        Form {
            Section {
                VStack(spacing: 8) {
                    Image("Logo").resizable().frame(width: 72, height: 72)
                        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                        .accessibilityHidden(true)
                    Text("HeatPlan, the full version").font(.title2.weight(.bold)).multilineTextAlignment(.center)
                    Text("You pay once. There is no subscription.").foregroundStyle(.secondary).multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
            }
            Section {
                FullVersionPart("thermometer.medium", "More than \(Store.freeThermometers) thermometers", "As many as your home has.")
                FullVersionPart("square.grid.2x2", "Widgets", "A room or the plan on the home screen, inside and outside on the lock screen.")
                FullVersionPart("tablecells", "The history as a CSV file", "For a spreadsheet.")
                FullVersionPart("server.rack", "Your own server", "For people who run thermopro-monitor at home, with its air conditioners.")
            }
            Section {
                if store.full {
                    Label("You have the full version. Thank you!", systemImage: "checkmark.circle.fill").foregroundStyle(Palette.ok)
                } else if let product = purchase.product {
                    Button {
                        Task { await purchase.buy { try await action($0) } }
                    } label: {
                        Text("Buy for \(product.displayPrice)").fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 30)
                    }
                    .disabled(purchase.busy)
                } else if purchase.busy {
                    ProgressView().frame(maxWidth: .infinity)
                } else {
                    Button("Try again") { Task { await purchase.load() } }
                }
                if !store.full {
                    Button("Restore purchase") { Task { await purchase.restore() } }.disabled(purchase.busy)
                }
            } footer: {
                if let message = purchase.message { Text(message) }
            }
        }
        .navigationTitle("Full version")
        .navigationBarTitleDisplayMode(.inline)
        .task { if !store.full { await purchase.load() } }
    }
}

/// Which thermometers the free version shows.
struct ShownThermometers: View {
    var body: some View {
        Form {
            Section {
                ThermometerChoices()
            } footer: {
                Text(ThermometerChoices.hint)
            }
            Section { NavigationLink("Full version") { FullVersionScreen() } }
        }
        .navigationTitle("Thermometers shown")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// A row of the list that opens a screen of its own.
struct NavigationSheet<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content
    @State private var open = false

    var body: some View {
        Button { open = true } label: {
            HStack {
                Image(systemName: "lock.fill").foregroundStyle(.secondary)
                Text(title)
                Spacer()
                Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(.tertiary)
            }
            .frame(minHeight: 50)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .sheet(isPresented: $open) {
            NavigationStack {
                content.toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { open = false } } }
            }
        }
    }
}
