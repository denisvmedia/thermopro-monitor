import SwiftUI
#if os(macOS)
import AppKit
typealias PlatformImage = NSImage
#else
import UIKit
typealias PlatformImage = UIImage
#endif

/// The few words and calls that differ between the Mac and a phone or
/// tablet. Whatever is more than that lives in the app of its platform.
@MainActor
enum Platform {
    #if os(macOS)
    static let device = "this Mac"
    static let settings = "System Settings"
    /// What picks something on the plan.
    static let click = "Click"
    static let background = Color(nsColor: .windowBackgroundColor)
    static let paper = Color(nsColor: .textBackgroundColor)
    static func open(_ url: URL) { NSWorkspace.shared.open(url) }
    #else
    static var device: String { UIDevice.current.userInterfaceIdiom == .pad ? "this iPad" : "this iPhone" }
    static let settings = "Settings"
    static let click = "Tap"
    static let background = Color(uiColor: .systemBackground)
    static let paper = Color(uiColor: .systemBackground)
    static func open(_ url: URL) { UIApplication.shared.open(url) }
    #endif
}

extension Image {
    init(platform image: PlatformImage) {
        #if os(macOS)
        self.init(nsImage: image)
        #else
        self.init(uiImage: image)
        #endif
    }
}
