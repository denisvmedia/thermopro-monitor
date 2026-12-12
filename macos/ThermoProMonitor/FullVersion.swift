import StoreKit
import SwiftUI

/// The full version in Settings: what there is to buy, and which
/// thermometers the free version shows.
struct FullVersionSettings: View {
    @Environment(Store.self) private var store

    var body: some View {
        Section {
            if store.full {
                LabeledContent("Full version", value: "Purchased")
            } else {
                LabeledContent("Full version") { FullVersionButton("Show and buy…", open: Screenshots.kind == "full") }
                if store.thermometers.count > Store.freeThermometers {
                    LabeledContent("Thermometers shown") { ShownThermometersButton() }
                }
                Text("The free version shows up to \(Store.freeThermometers) thermometers. One purchase opens the rest, here and in HeatPlan on an iPhone and iPad.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

/// Opens what the full version has. With a lock it stands where a part of
/// the full version would be.
struct FullVersionButton: View {
    let title: String
    let locked: Bool
    @State private var open: Bool

    init(_ title: String, locked: Bool = false, open: Bool = false) {
        (self.title, self.locked) = (title, locked)
        _open = State(initialValue: open)
    }

    var body: some View {
        Button { open = true } label: {
            if locked { Label(title, systemImage: "lock.fill") } else { Text(title) }
        }
        .help(locked ? "A part of the full version" : "")
        .sheet(isPresented: $open) { FullVersionSheet() }
    }
}

private struct ShownThermometersButton: View {
    @State private var open = false

    var body: some View {
        Button("Choose…") { open = true }
            .sheet(isPresented: $open) { ShownThermometersSheet() }
    }
}

/// In the sidebar, under the thermometers: the free version hides some.
struct HiddenThermometers: View {
    @Environment(Store.self) private var store
    @State private var open = false

    var body: some View {
        let hidden = store.thermometers.filter { !$0.shown }.count
        if hidden > 0 {
            Button { open = true } label: {
                Label("\(hidden) more thermometer\(hidden == 1 ? "" : "s")…", systemImage: "lock.fill")
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Choose which thermometers the free version shows")
            .sheet(isPresented: $open) { ShownThermometersSheet() }
        }
    }
}

/// What the full version has, and the way to buy it.
struct FullVersionSheet: View {
    @Environment(Store.self) private var store
    @Environment(Purchase.self) private var purchase
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 18) {
            VStack(spacing: 6) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 72, height: 72).accessibilityHidden(true)
                Text("HeatPlan, the full version").font(.title2.weight(.bold))
                Text("You pay once. There is no subscription.").foregroundStyle(.secondary)
            }
            VStack(alignment: .leading, spacing: 14) {
                FullVersionPart("thermometer.medium", "More than \(Store.freeThermometers) thermometers", "As many as your home has.")
                FullVersionPart("tablecells", "The history as a CSV file", "For a spreadsheet.")
                FullVersionPart("server.rack", "Your own server", "For people who run thermopro-monitor at home, with its air conditioners.")
                FullVersionPart("iphone", "Your iPhone and iPad too", "The same purchase opens the full version there, with widgets. Use the same Apple Account.")
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            if let message = purchase.message {
                Text(message).font(.callout).foregroundStyle(.secondary)
                    .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            }
            if store.full {
                Label("You have the full version. Thank you!", systemImage: "checkmark.circle.fill").foregroundStyle(Palette.ok)
            }
            buttons.controlSize(.large)
        }
        .padding(24)
        .frame(width: 440)
        // A sheet opened from a settings row would take the row's alignment.
        .multilineTextAlignment(.leading)
        .onExitCommand { dismiss() }
        .task { if !store.full { await purchase.load() } }
    }

    private var buttons: some View {
        HStack {
            if store.full {
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            } else {
                Button("Restore purchase") { Task { await purchase.restore() } }.disabled(purchase.busy)
                Spacer()
                if purchase.busy { ProgressView().controlSize(.small) }
                Button("Not now") { dismiss() }
                if let product = purchase.product {
                    Button("Buy for \(product.displayPrice)") {
                        Task { await purchase.buy { try await $0.purchase() } }
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(purchase.busy)
                } else if !purchase.busy {
                    Button("Try again") { Task { await purchase.load() } }
                }
            }
        }
    }
}

/// Which thermometers the free version shows.
private struct ShownThermometersSheet: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            UpTo(height: 480) {
                Form {
                    Section("Thermometers shown") { ThermometerChoices() }
                    Text(ThermometerChoices.hint).font(.caption).foregroundStyle(.secondary)
                }
                .formStyle(.grouped)
            }
            HStack {
                FullVersionButton("Full version…")
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
            .padding([.horizontal, .bottom], 20)
        }
        .frame(width: 400)
        .multilineTextAlignment(.leading)
        .onExitCommand { dismiss() }
    }
}
