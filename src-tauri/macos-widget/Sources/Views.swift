import SwiftUI
import WidgetKit

// Colours from src/App.css.
private let backdrop = Color(hex: "#0f0e1a")

/// macOS draws desktop widgets in full colour, or, with the clear and tinted
/// styles and while another app is in front, in a single colour. Then only
/// opacity survives: anything opaque turns into a solid white shape, so fills
/// have to be translucent and can't be told apart by hue.
private struct Palette {
    let fullColor: Bool

    init(_ mode: WidgetRenderingMode) { fullColor = mode == .fullColor }

    var text: Color { fullColor ? Color(hex: "#e9e7f7") : .white }
    var secondary: Color { fullColor ? Color(hex: "#a7a3cc") : .white.opacity(0.7) }
    var accent: Color { fullColor ? Color(hex: "#1dccb2") : .white }
    var activeRow: Color { fullColor ? Color(hex: "#211d3c") : .white.opacity(0.18) }
    var icon: Color { fullColor ? Color(hex: "#0b0a16") : .white }

    /// The app's `linear-gradient(150deg, color, color + "cc")`.
    func avatar(_ profile: Profile) -> LinearGradient {
        let color = fullColor ? Color(hex: profile.color) : .white.opacity(0.2)
        return LinearGradient(
            colors: [color, fullColor ? color.opacity(0.8) : color],
            startPoint: UnitPoint(x: 0.16, y: -0.09), endPoint: UnitPoint(x: 0.84, y: 1.09)
        )
    }
}

struct WidgetView: View {
    @Environment(\.widgetFamily) private var family
    let entry: ProfilesEntry

    var body: some View {
        Content(data: entry.data, failure: entry.failure, family: family)
            .containerBackground(backdrop, for: .widget)
            .environment(\.colorScheme, .dark)
    }
}

struct Content: View {
    let data: ProfilesData
    let failure: String?
    let family: WidgetFamily

    var body: some View {
        if let failure {
            Message(title: "Couldn't switch profile", detail: failure)
        } else if data.profiles.isEmpty {
            Message(title: "No profiles yet", detail: "Click to add one in GitVerse")
        } else if family == .systemSmall {
            if let next = data.next {
                SwitchButton(to: next) { ActiveProfile(profile: data.active, next: next) }
            } else {
                ActiveProfile(profile: data.active, next: nil)
            }
        } else {
            ProfileList(data: data, limit: family == .systemLarge ? 6 : 3)
        }
    }
}

/// Switches in place. Clicks that miss every button open GitVerse, so buttons
/// include the space around them.
private struct SwitchButton<Label: View>: View {
    let profile: Profile
    let label: Label

    init(to profile: Profile, @ViewBuilder label: () -> Label) {
        self.profile = profile
        self.label = label()
    }

    var body: some View {
        Button(intent: SwitchIntent(profile)) {
            label.contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

private struct Message: View {
    @Environment(\.widgetContentMargins) private var margins
    @Environment(\.widgetRenderingMode) private var mode
    let title: String
    let detail: String

    var body: some View {
        VStack(spacing: 4) {
            Text(title).font(.headline).foregroundStyle(Palette(mode).text)
            Text(detail).font(.caption).foregroundStyle(Palette(mode).secondary)
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(margins)
    }
}

/// Small widgets are a single click target, so this one shows the active
/// profile and switches to the next one.
private struct ActiveProfile: View {
    @Environment(\.widgetContentMargins) private var margins
    @Environment(\.widgetRenderingMode) private var mode
    let profile: Profile?
    let next: Profile?

    var body: some View {
        if let profile {
            VStack(alignment: .leading, spacing: 2) {
                Avatar(profile: profile, size: 38)
                Spacer(minLength: 0)
                Text(profile.label).font(.headline).foregroundStyle(Palette(mode).text)
                Text(profile.email).font(.caption).foregroundStyle(Palette(mode).secondary)
                if let next {
                    HStack(spacing: 4) {
                        Icon("ui-sync", size: 11)
                        Text(next.label).font(.caption.weight(.semibold))
                    }
                    .foregroundStyle(Palette(mode).accent)
                    .padding(.top, 4)
                    .accessibilityElement(children: .combine)
                    .accessibilityLabel("Switch to \(next.label)")
                }
            }
            .lineLimit(1)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .padding(margins)
        } else {
            Message(title: "No active profile", detail: next.map { "Click to use \($0.label)" } ?? "")
        }
    }
}

private struct ProfileList: View {
    @Environment(\.widgetContentMargins) private var margins
    let data: ProfilesData
    let limit: Int

    var body: some View {
        VStack(spacing: 0) {
            ForEach(data.visible(limit: limit)) { profile in
                SwitchButton(to: profile) {
                    Row(profile: profile, active: profile.id == data.activeId)
                        .padding(.vertical, 2)
                        .padding(.leading, margins.leading)
                        .padding(.trailing, margins.trailing)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.top, margins.top - 2)
    }
}

private struct Row: View {
    @Environment(\.widgetRenderingMode) private var mode
    let profile: Profile
    let active: Bool

    var body: some View {
        HStack(spacing: 10) {
            Avatar(profile: profile, size: 28)
            VStack(alignment: .leading, spacing: 0) {
                Text(profile.label).font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(Palette(mode).text)
                Text(profile.email).font(.system(size: 11)).foregroundStyle(Palette(mode).secondary)
            }
            .lineLimit(1)
            Spacer(minLength: 0)
            if active {
                Icon("ui-check", size: 14).foregroundStyle(Palette(mode).accent)
            }
        }
        .padding(.horizontal, 8)
        .frame(height: 40)
        .background(active ? Palette(mode).activeRow : .clear, in: RoundedRectangle(cornerRadius: 9))
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(active ? .isSelected : [])
    }
}

/// Mirrors src/components/shared/Avatar.tsx.
private struct Avatar: View {
    @Environment(\.widgetRenderingMode) private var mode
    let profile: Profile
    let size: CGFloat

    var body: some View {
        Icon(profile: profile, size: (size * 0.56).rounded())
            .foregroundStyle(Palette(mode).icon)
            .frame(width: size, height: size)
            .background(Palette(mode).avatar(profile), in: RoundedRectangle(cornerRadius: size * 0.32))
    }
}
