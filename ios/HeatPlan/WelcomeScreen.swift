import SwiftUI

/// The first start: what the app does, Bluetooth with the reason next to
/// the button, the thermometers as they are heard, and the floor plan.
struct WelcomeScreen: View {
    /// Goes on to the app with the plan editor over it.
    let draw: () -> Void
    @Environment(Store.self) private var store
    @State private var listening = Listening()

    var body: some View {
        ScrollView {
            VStack(spacing: 22) {
                VStack(spacing: 6) {
                    Image("Logo").resizable().frame(width: 84, height: 84)
                        .clipShape(RoundedRectangle(cornerRadius: 19, style: .continuous))
                        .accessibilityHidden(true)
                    Text("HeatPlan").font(.largeTitle.weight(.bold))
                    Text("Your home as a heat map, for ThermoPro thermometers").foregroundStyle(.secondary).multilineTextAlignment(.center)
                }
                .padding(.top, 24)
                VStack(alignment: .leading, spacing: 20) {
                    bluetooth
                    if store.bluetooth == nil {
                        step("thermometer.medium", listening.title, listening.hint)
                        ForEach(listening.heard) { found($0) }
                    } else {
                        step("thermometer.medium", "Find the thermometers", "They appear by themselves, with no pairing.")
                    }
                    step("square.split.bottomrightquarter", "Draw your home", "Start from a simple floor plan and change it until it looks like your home.")
                    step("clock", "Open it at home", "\(Platform.device.prefix(1).uppercased())\(Platform.device.dropFirst()) hears the thermometers only while the app is open. It can recover missed readings from supported thermometers when they are in range again.")
                }
            }
            .frame(maxWidth: 480)
            .padding(.horizontal, 24)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 6) {
                Button {
                    store.welcomeDone()
                    draw()
                } label: {
                    Text("Draw your floor plan").frame(maxWidth: .infinity, minHeight: 36)
                }
                .buttonStyle(.borderedProminent)
                HStack {
                    Button("Not now") { store.welcomeDone() }.frame(minHeight: 44)
                    Spacer()
                    Button("Look at an example") { store.showDemo(true) }.frame(minHeight: 44)
                }
                Text(Legal.short).font(.caption2).foregroundStyle(.secondary)
            }
            .frame(maxWidth: 480)
            .padding(.horizontal, 24)
            .padding(.vertical, 10)
            .frame(maxWidth: .infinity)
            .background(.bar)
        }
        .task { await listening.listen(to: store) }
    }

    @ViewBuilder private var bluetooth: some View {
        if store.bluetoothAsk {
            step("antenna.radiowaves.left.and.right", "Allow Bluetooth", "The thermometers send their readings over Bluetooth. There is no account and no server.")
            Button("Continue") { store.allowBluetooth() }.buttonStyle(.bordered).controlSize(.large).padding(.leading, 46)
        } else if let problem = store.bluetooth {
            step("exclamationmark.triangle", "Bluetooth", problem)
            if store.bluetoothDenied {
                Button("Open Settings") { BluetoothAccess.openSettings() }.buttonStyle(.bordered).controlSize(.large).padding(.leading, 46)
            }
        } else {
            step("checkmark.circle.fill", "Bluetooth is on", "The app needs no account and no server.")
        }
    }

    private func found(_ h: HeardSensor) -> some View {
        HStack(spacing: 8) {
            Text(h.sensor).font(.body.monospaced().weight(.semibold))
            Spacer(minLength: 4)
            Text("\(Degrees.text(h.temperature))  \(Int(h.humidity.rounded()))%").monospacedDigit().foregroundStyle(.secondary)
            Image(systemName: "checkmark.circle.fill").foregroundStyle(Palette.ok).accessibilityHidden(true)
        }
        .padding(12)
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .padding(.leading, 46)
        .accessibilityElement(children: .combine)
        .transition(.scale(scale: 0.9).combined(with: .opacity))
    }

    private func step(_ symbol: String, _ title: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 16) {
            Image(systemName: symbol).font(.title2).foregroundStyle(.tint).frame(width: 30).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline)
                Text(text).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
