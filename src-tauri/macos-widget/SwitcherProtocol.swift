import Foundation

/// Between the widget and Switcher/main.swift; compiled into both.
@objc(GitVerseSwitcher) protocol Switcher {
    /// Replies with what went wrong, or nil once the profile is active.
    func activate(_ id: String, reply: @escaping @Sendable (String?) -> Void)
}

let switcherService = "com.gitverse.app.switcher"
