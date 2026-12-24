import SwiftUI

/// One of the app's own icons, in the current foreground style. icons.mjs turns
/// them into the SVG files loaded here.
struct Icon: View {
    let name: String
    let size: CGFloat

    init(_ name: String, size: CGFloat) {
        self.name = name
        self.size = size
    }

    /// Unknown names get the GitVerse mark, as in the app.
    init(profile: Profile, size: CGFloat) {
        let known = profile.icon.flatMap { Self.file($0) } != nil
        self.init(known ? profile.icon! : "gitverse", size: size)
    }

    private static func file(_ name: String) -> URL? {
        Bundle.main.url(forResource: name, withExtension: "svg", subdirectory: "Icons")
    }

    /// WidgetKit stores what the widget draws as images, so draw the icon with
    /// pixels to spare: enough for any display.
    private var image: CGImage? {
        guard let file = Self.file(name), let svg = NSImage(contentsOf: file) else { return nil }
        let pixels = Int(size * 4)
        guard let context = CGContext(
            data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return nil }
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
        svg.draw(in: CGRect(x: 0, y: 0, width: pixels, height: pixels))
        return context.makeImage()
    }

    var body: some View {
        if let image {
            Image(decorative: image, scale: 4).renderingMode(.template)
        }
    }
}
