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

    var secondary: Color { fullColor ? Color(hex: "#a7a3cc") : .white.opacity(0.7) }
    var accent: Color { fullColor ? Color(hex: "#1dccb2") : .white }
    var activeRow: Color { fullColor ? Color(hex: "#211d3c") : .white.opacity(0.18) }
    var symbol: Color { fullColor ? backdrop : .white }

    func avatar(_ profile: Profile) -> Color {
        fullColor ? Color(hex: profile.color) : .white.opacity(0.2)
    }
}

struct WidgetView: View {
    @Environment(\.widgetFamily) private var family
    let data: ProfilesData

    var body: some View {
        Content(data: data, family: family)
            .containerBackground(backdrop, for: .widget)
            .environment(\.colorScheme, .dark)
    }
}

struct Content: View {
    let data: ProfilesData
    let family: WidgetFamily

    var body: some View {
        if data.profiles.isEmpty {
            Message(title: "No profiles yet", detail: "Click to add one in GitVerse")
        } else if family == .systemSmall {
            ActiveProfile(profile: data.active, next: data.next)
                .widgetURL(data.next?.switchURL)
        } else {
            ProfileList(data: data, limit: family == .systemLarge ? 6 : 3)
        }
    }
}

private struct Message: View {
    @Environment(\.widgetRenderingMode) private var mode
    let title: String
    let detail: String

    var body: some View {
        VStack(spacing: 4) {
            Text(title).font(.headline).foregroundStyle(.white)
            Text(detail).font(.caption).foregroundStyle(Palette(mode).secondary)
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// Small widgets are a single click target, so this one shows the active
/// profile and switches to the next one.
private struct ActiveProfile: View {
    @Environment(\.widgetRenderingMode) private var mode
    let profile: Profile?
    let next: Profile?

    var body: some View {
        if let profile {
            VStack(alignment: .leading, spacing: 2) {
                Avatar(profile: profile, size: 38)
                Spacer(minLength: 0)
                Text(profile.label).font(.headline).foregroundStyle(.white)
                Text(profile.email).font(.caption).foregroundStyle(Palette(mode).secondary)
                if let next {
                    Label(next.label, systemImage: "arrow.triangle.2.circlepath")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(Palette(mode).accent)
                        .padding(.top, 4)
                        .accessibilityLabel("Switch to \(next.label)")
                }
            }
            .lineLimit(1)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        } else {
            Message(title: "No active profile", detail: next.map { "Click to use \($0.label)" } ?? "")
        }
    }
}

private struct ProfileList: View {
    let data: ProfilesData
    let limit: Int

    var body: some View {
        VStack(spacing: 4) {
            ForEach(data.visible(limit: limit)) { profile in
                Link(destination: profile.switchURL) {
                    Row(profile: profile, active: profile.id == data.activeId)
                }
            }
            Spacer(minLength: 0)
        }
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
                    .foregroundStyle(.white)
                Text(profile.email).font(.system(size: 11)).foregroundStyle(Palette(mode).secondary)
            }
            .lineLimit(1)
            Spacer(minLength: 0)
            if active {
                Image(systemName: "checkmark").font(.system(size: 12, weight: .bold))
                    .foregroundStyle(Palette(mode).accent)
            }
        }
        .padding(.horizontal, 8)
        .frame(height: 40)
        .background(active ? Palette(mode).activeRow : .clear, in: RoundedRectangle(cornerRadius: 9))
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(active ? .isSelected : [])
    }
}

private struct Avatar: View {
    @Environment(\.widgetRenderingMode) private var mode
    let profile: Profile
    let size: CGFloat

    var body: some View {
        Image(systemName: symbol(for: profile.icon))
            .font(.system(size: size * 0.45, weight: .semibold))
            .foregroundStyle(Palette(mode).symbol)
            .frame(width: size, height: size)
            .background(Palette(mode).avatar(profile), in: RoundedRectangle(cornerRadius: size * 0.32))
    }
}
