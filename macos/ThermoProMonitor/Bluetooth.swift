import AppKit
import CoreBluetooth

/// Asks macOS for Bluetooth access and reports the answer. The Rust scanner
/// (btleplug) only works once access is allowed; creating a central manager
/// is what makes macOS show its prompt.
@MainActor
final class BluetoothAccess: NSObject, CBCentralManagerDelegate {
    private var manager: CBCentralManager?
    private var onChange: ((CBManagerAuthorization, CBManagerState) -> Void)?

    func request(_ onChange: @escaping (CBManagerAuthorization, CBManagerState) -> Void) {
        self.onChange = onChange
        if let m = manager {
            onChange(CBManager.authorization, m.state)
        } else {
            manager = CBCentralManager(delegate: self, queue: .main, options: [CBCentralManagerOptionShowPowerAlertKey: true])
        }
    }

    nonisolated func centralManagerDidUpdateState(_ central: CBCentralManager) {
        let state = central.state
        MainActor.assumeIsolated {
            onChange?(CBManager.authorization, state)
        }
    }

    static func openSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Bluetooth") {
            NSWorkspace.shared.open(url)
        }
    }
}
