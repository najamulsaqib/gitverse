import WidgetKit

/// Called from src-tauri/src/commands/widget.rs. WidgetCenter has no
/// Objective-C interface, so Rust can't reach it directly.
@_cdecl("gitverse_reload_widgets")
public func reloadWidgets() {
    WidgetCenter.shared.reloadAllTimelines()
}
