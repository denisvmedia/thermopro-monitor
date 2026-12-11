import StoreKit
import SwiftUI

/// The full version: one purchase that stays, for every device of the same
/// Apple Account. The App Store keeps what was bought; the app asks it at
/// each start and remembers the answer for a start without a connection.
@MainActor @Observable
final class Purchase {
    static let id = "uk.vojt.denis.thermopro_monitor.full"

    /// A build for the developer's own device has everything, see
    /// docs/ios-release.md. The release script never makes one.
    #if UNLOCKED
    static let unlocked = true
    #else
    static let unlocked = false
    #endif

    private(set) var product: Product?
    private(set) var busy = false
    /// What went wrong, or what the person has to wait for.
    private(set) var message: String?
    @ObservationIgnored private var listening: Task<Void, Never>?
    @ObservationIgnored private weak var store: Store?

    /// Follows the App Store while the app runs: a purchase on another
    /// device, one that a parent allowed, or a refund.
    func follow(_ store: Store) {
        guard listening == nil, Pictures.screen == nil, !Self.unlocked else { return }
        self.store = store
        listening = Task { [weak self] in
            await self?.check()
            for await result in StoreKit.Transaction.updates {
                if case .verified(let t) = result { await t.finish() }
                await self?.check()
            }
        }
    }

    /// Whether the full version is bought, by the App Store's signed word.
    private func check() async {
        var owned = false
        for await result in StoreKit.Transaction.currentEntitlements {
            if case .verified(let t) = result, t.productID == Self.id, t.revocationDate == nil { owned = true }
        }
        if owned { message = nil }
        if let store, store.full != owned { store.full = owned }
    }

    func load() async {
        guard product == nil, Pictures.screen == nil else { return }
        busy = true
        defer { busy = false }
        product = try? await Product.products(for: [Self.id]).first
        message = product == nil ? "The App Store does not answer. Check the connection and try again." : nil
    }

    func buy(_ purchase: PurchaseAction) async {
        guard let product, !busy else { return }
        (busy, message) = (true, nil)
        defer { busy = false }
        do {
            switch try await purchase(product) {
            case .success(.verified(let t)):
                await t.finish()
                await check()
            case .success(.unverified):
                message = "The App Store's answer could not be checked. Nothing was unlocked. Try “Restore purchase”."
            case .pending:
                message = "The purchase waits for approval. The full version opens by itself after that."
            case .userCancelled:
                break
            @unknown default:
                break
            }
        } catch {
            message = error.localizedDescription
        }
    }

    /// Apple asks for it: bought before, but this device does not know.
    func restore() async {
        guard !busy else { return }
        (busy, message) = (true, nil)
        defer { busy = false }
        do {
            try await AppStore.sync()
            await check()
            if store?.full == false { message = "This Apple Account has not bought the full version." }
        } catch StoreKitError.userCancelled {
        } catch {
            message = error.localizedDescription
        }
    }
}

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
                row("thermometer.medium", "More than \(Store.freeThermometers) thermometers", "As many as your home has.")
                row("square.grid.2x2", "Widgets", "A room or the plan on the home screen, inside and outside on the lock screen.")
                row("tablecells", "The history as a CSV file", "For a spreadsheet.")
                row("server.rack", "Your own server", "For people who run thermopro-monitor at home, with its air conditioners.")
            }
            Section {
                if store.full {
                    Label("You have the full version. Thank you!", systemImage: "checkmark.circle.fill").foregroundStyle(Palette.ok)
                } else if let product = purchase.product {
                    Button {
                        Task { await purchase.buy(action) }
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

    private func row(_ symbol: String, _ title: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 14) {
            Image(systemName: symbol).font(.title3).foregroundStyle(.tint).frame(width: 28).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).fontWeight(.semibold)
                Text(text).font(.subheadline).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// Which thermometers the free version shows.
struct ShownThermometers: View {
    @Environment(Store.self) private var store

    var body: some View {
        let all = store.thermometers
        let shown = all.filter(\.shown).map(\.id)
        Form {
            Section {
                ForEach(all.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }) { t in
                    Button {
                        store.chosen = shown.contains(t.id) ? shown.filter { $0 != t.id } : shown + [t.id]
                    } label: {
                        HStack {
                            Text(t.name)
                            if t.name != t.id { Text(t.id).foregroundStyle(.secondary) }
                            Spacer()
                            if t.shown { Image(systemName: "checkmark").foregroundStyle(.tint) }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    // One has to stay, and there is room for so many.
                    .disabled(t.shown ? shown.count == 1 : shown.count >= Store.freeThermometers)
                    .accessibilityAddTraits(t.shown ? .isSelected : [])
                }
            } footer: {
                Text("The free version shows up to \(Store.freeThermometers) thermometers. To show another one, take one off first. The history of the others is recorded too and is there when you buy the full version.")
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
