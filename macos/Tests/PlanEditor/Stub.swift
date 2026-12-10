import Foundation

/// The one part of the app the editor's model needs: where to keep the
/// picture to trace.
enum Store {
    static var dataFolder: URL { FileManager.default.temporaryDirectory }
}
