import SwiftUI
import WidgetKit

struct ProfilesEntry: TimelineEntry {
    let date: Date
    let data: ProfilesData
}

struct ProfilesProvider: TimelineProvider {
    func placeholder(in context: Context) -> ProfilesEntry {
        ProfilesEntry(date: .now, data: ProfilesData())
    }

    func getSnapshot(in context: Context, completion: @escaping (ProfilesEntry) -> Void) {
        let data = ProfilesData.load()
        // The gallery should show what the widget looks like, not an empty state.
        let preview = context.isPreview && data.profiles.isEmpty
        completion(ProfilesEntry(date: .now, data: preview ? .sample : data))
    }

    /// GitVerse reloads the widget whenever profiles change; the periodic
    /// refresh only catches edits made to the file by hand.
    func getTimeline(in context: Context, completion: @escaping (Timeline<ProfilesEntry>) -> Void) {
        let entry = ProfilesEntry(date: .now, data: .load())
        completion(Timeline(entries: [entry], policy: .after(.now.addingTimeInterval(1800))))
    }
}

extension ProfilesData {
    static let sample = ProfilesData(
        profiles: [
            Profile(id: "1", label: "Personal", email: "you@home.dev", color: "#7b72e8", icon: "cat"),
            Profile(id: "2", label: "Work", email: "you@company.com", color: "#1dccb2", icon: "briefcase"),
        ],
        activeId: "1"
    )
}

@main
struct GitVerseWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "profiles", provider: ProfilesProvider()) { entry in
            WidgetView(data: entry.data)
        }
        .configurationDisplayName("Git Profiles")
        .description("See your active git identity and switch with one click.")
        .supportedFamilies([.systemMedium, .systemLarge, .systemSmall])
    }
}
