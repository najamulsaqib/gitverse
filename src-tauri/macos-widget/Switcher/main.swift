import Foundation

/// Switches profiles for the widget, without opening GitVerse.
///
/// The widget is sandboxed, as WidgetKit requires, and so is anything it starts:
/// it can't run git or change `~/.ssh`. An XPC service is not bound by that. This
/// one sits inside the widget, where only the widget can reach it, and leaves
/// the work to `gitverse --switch` (src-tauri/src/instance.rs).
final class Service: NSObject, NSXPCListenerDelegate, Switcher {
    /// Two quick clicks must not switch at the same time.
    private let queue = DispatchQueue(label: switcherService)

    func listener(_ listener: NSXPCListener, shouldAcceptNewConnection connection: NSXPCConnection) -> Bool {
        connection.exportedInterface = NSXPCInterface(with: Switcher.self)
        connection.exportedObject = self
        connection.resume()
        return true
    }

    func activate(_ id: String, reply: @escaping @Sendable (String?) -> Void) {
        queue.async { reply(self.run(["--switch", id])) }
    }

    private func run(_ arguments: [String]) -> String? {
        // GitVerse.app/Contents/PlugIns/GitVerseWidget.appex/Contents/XPCServices/Switcher.xpc
        var contents = Bundle.main.bundleURL
        for _ in 1...5 { contents.deleteLastPathComponent() }

        let process = Process()
        let errors = Pipe()
        process.executableURL = contents.appendingPathComponent("MacOS/gitverse")
        process.arguments = arguments
        process.standardError = errors
        do {
            try process.run()
        } catch {
            return error.localizedDescription
        }
        let output = String(decoding: errors.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        process.waitUntilExit()
        return process.terminationStatus == 0 ? nil : output.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

let service = Service()
let listener = NSXPCListener.service()
listener.delegate = service
listener.resume()
