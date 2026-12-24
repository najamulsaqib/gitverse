import Foundation
import SwiftUI

/// The part of `~/.gitverse/profiles.json` the widget shows. Mirrors `Profile`
/// and `ProfilesData` in src-tauri/src/models.rs.
struct Profile: Decodable, Identifiable {
    let id: String
    let label: String
    let email: String
    let color: String
    let icon: String?

    /// Handled by `open_urls` in src-tauri/src/commands/widget.rs.
    var switchURL: URL {
        var url = URLComponents()
        url.scheme = "gitverse"
        url.host = "switch"
        url.queryItems = [URLQueryItem(name: "id", value: id)]
        return url.url!
    }
}

struct ProfilesData: Decodable {
    var profiles: [Profile] = []
    var activeId: String?

    var active: Profile? { profiles.first { $0.id == activeId } }

    /// The profile after the active one, wrapping around; nil if there is no
    /// other profile to switch to.
    var next: Profile? {
        guard let index = profiles.firstIndex(where: { $0.id == activeId }) else {
            return profiles.first
        }
        return profiles.count > 1 ? profiles[(index + 1) % profiles.count] : nil
    }

    /// The first `limit` profiles, always including the active one.
    func visible(limit: Int) -> [Profile] {
        var shown = Array(profiles.prefix(limit))
        if let active, !shown.contains(where: { $0.id == active.id }) {
            shown[shown.count - 1] = active
        }
        return shown
    }

    /// The extension is sandboxed, so `NSHomeDirectory()` is its own container.
    /// Widget.entitlements grants read access to the real `~/.gitverse`.
    static func load() -> ProfilesData {
        guard let home = getpwuid(getuid())?.pointee.pw_dir else { return ProfilesData() }
        let file = URL(fileURLWithPath: String(cString: home))
            .appendingPathComponent(".gitverse/profiles.json")
        do {
            return try JSONDecoder().decode(ProfilesData.self, from: Data(contentsOf: file))
        } catch {
            NSLog("GitVerse widget could not read profiles: \(error)")
            return ProfilesData()
        }
    }
}

extension Color {
    /// `#rrggbb`, falling back to the app's indigo.
    init(hex: String) {
        let value = UInt32(hex.dropFirst(), radix: 16) ?? 0x7b72e8
        self.init(
            red: Double(value >> 16 & 0xff) / 255,
            green: Double(value >> 8 & 0xff) / 255,
            blue: Double(value & 0xff) / 255
        )
    }
}

/// SF Symbols matching the lucide icons in
/// src/components/shared/identityIcons.tsx.
private let symbols: [String: String] = [
    "user": "person.fill", "briefcase": "briefcase.fill",
    "code": "chevron.left.forwardslash.chevron.right", "terminal": "terminal.fill",
    "rocket": "paperplane.fill", "bot": "cpu.fill", "ghost": "theatermasks.fill",
    "cat": "cat.fill", "heart": "heart.fill", "star": "star.fill",
    "sparkles": "sparkles", "gem": "diamond.fill", "crown": "crown.fill",
    "zap": "bolt.fill", "flame": "flame.fill", "coffee": "cup.and.saucer.fill",
    "leaf": "leaf.fill", "cloud": "cloud.fill", "moon": "moon.fill",
    "globe": "globe", "compass": "safari.fill", "anchor": "ferry.fill",
    "shield": "shield.fill",
]

func symbol(for icon: String?) -> String {
    symbols[icon ?? ""] ?? "arrow.triangle.branch"
}
