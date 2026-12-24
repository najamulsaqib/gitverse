import AppIntents
import Foundation
import WidgetKit

/// Runs when a profile is clicked. Unlike a link, an intent runs in the widget
/// and doesn't open GitVerse.
///
/// The system finds it through Metadata.appintents, which Xcode would generate.
/// The Command Line Tools can't, so that is written by hand: update it when
/// changing the name, title, or parameters here.
struct SwitchIntent: AppIntent {
    static let title: LocalizedStringResource = "Switch Git Profile"
    static let isDiscoverable = false

    @Parameter(title: "Profile")
    var profile: String

    init() {}
    init(_ profile: Profile) { self.profile = profile.id }

    func perform() async throws -> some IntentResult {
        if ProfilesData.load().activeId != profile {
            SwitchFailure.save(await activate(profile))
            // The system only refreshes the widget that was clicked.
            WidgetCenter.shared.reloadAllTimelines()
        }
        return .result()
    }
}

/// Returns what went wrong, or nil once the profile is active.
private func activate(_ id: String) async -> String? {
    let connection = NSXPCConnection(serviceName: switcherService)
    connection.remoteObjectInterface = NSXPCInterface(with: Switcher.self)
    connection.resume()
    defer { connection.invalidate() }

    return await withCheckedContinuation { result in
        // Exactly one of the two closures is called.
        let switcher = connection.remoteObjectProxyWithErrorHandler {
            result.resume(returning: $0.localizedDescription)
        } as! Switcher
        switcher.activate(id) { result.resume(returning: $0) }
    }
}

/// Why the last click didn't switch, shown in the widget for a few seconds.
struct SwitchFailure {
    let message: String
    let until: Date

    static func save(_ message: String?) {
        UserDefaults.standard.set(message, forKey: "failure")
        UserDefaults.standard.set(Date.now.addingTimeInterval(8), forKey: "failureUntil")
    }

    static var current: SwitchFailure? {
        guard let message = UserDefaults.standard.string(forKey: "failure"),
            let until = UserDefaults.standard.object(forKey: "failureUntil") as? Date,
            until > .now
        else { return nil }
        return SwitchFailure(message: message, until: until)
    }
}
