import StoreKit
import SwiftUI

/// The full version: one purchase that stays, for every device of the same
/// Apple Account. The App Store keeps what was bought; the app asks it at
/// each start and remembers the answer for a start without a connection.
@MainActor @Observable
final class Purchase {
    static let id = "uk.vojt.denis.thermopro_monitor.full"

    /// A build for the developer's own device has everything. The release
    /// script never makes one.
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
    @ObservationIgnored private var entitlementRevision = 0

    /// Follows the App Store while the app runs: a purchase on another
    /// device, one that a parent allowed, or a refund.
    func follow(_ store: Store) {
        guard listening == nil, Pictures.screen == nil, !Self.unlocked else { return }
        self.store = store
        listening = Task { [weak self] in
            await self?.check()
            for await result in StoreKit.Transaction.updates {
                if case .verified(let transaction) = result {
                    await self?.apply(transaction)
                    await transaction.finish()
                }
            }
        }
    }

    /// Whether the full version is bought, by the App Store's signed word.
    private func check(excluding revokedID: UInt64? = nil) async {
        entitlementRevision += 1
        let revision = entitlementRevision
        var owned = false
        for await result in StoreKit.Transaction.currentEntitlements {
            if case .verified(let transaction) = result,
               transaction.productID == Self.id, transaction.revocationDate == nil,
               transaction.id != revokedID { owned = true }
        }
        guard revision == entitlementRevision else { return }
        setOwned(owned)
    }

    private func apply(_ transaction: StoreKit.Transaction) async {
        guard transaction.productID == Self.id else { return }
        if transaction.revocationDate == nil {
            entitlementRevision += 1
            setOwned(true)
        } else {
            await check(excluding: transaction.id)
        }
    }

    private func setOwned(_ owned: Bool) {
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

    func buy(_ start: (Product) async throws -> Product.PurchaseResult) async {
        guard let product, !busy else { return }
        (busy, message) = (true, nil)
        defer { busy = false }
        do {
            switch try await start(product) {
            case .success(.verified(let transaction)):
                // The verified result may arrive before the entitlement query sees it.
                await apply(transaction)
                await transaction.finish()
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

/// A line of what the full version has.
struct FullVersionPart: View {
    let symbol: String
    let title: String
    let text: String

    init(_ symbol: String, _ title: String, _ text: String) {
        (self.symbol, self.title, self.text) = (symbol, title, text)
    }

    var body: some View {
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

/// The rows that choose which thermometers the free version shows.
struct ThermometerChoices: View {
    static let hint = "The free version shows up to \(Store.freeThermometers) thermometers. To show another one, take one off first. The history of the others is recorded too and is there when you buy the full version."
    @Environment(Store.self) private var store

    var body: some View {
        let all = store.thermometers
        let shown = all.filter(\.shown).map(\.id)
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
    }
}
