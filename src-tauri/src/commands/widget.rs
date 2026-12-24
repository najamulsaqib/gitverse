use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::commands::profiles::read_profiles;
use crate::commands::ssh::home_dir;
use crate::models::WidgetPrefs;

pub const MAIN: &str = "main";
pub const WIDGET: &str = "widget";

/// macOS has a real widget: the WidgetKit extension in src-tauri/macos-widget,
/// which people add from the widget gallery. Elsewhere the widget is a small
/// floating window managed by this module.
pub const NATIVE: bool = cfg!(target_os = "macos");

// Logical pixels; these mirror the layout in src/components/Widget/Widget.tsx.
const WIDTH: f64 = 232.0;
const HEADER_HEIGHT: f64 = 34.0;
const ROW_HEIGHT: f64 = 46.0;
const PADDING: f64 = 8.0;
/// Beyond this many profiles the list scrolls instead of growing.
const MAX_ROWS: usize = 6;
const SCREEN_MARGIN: f64 = 24.0;

#[derive(Default)]
pub struct WidgetState(Mutex<WidgetPrefs>);

impl WidgetState {
    fn get(&self) -> WidgetPrefs {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn update(&self, change: impl FnOnce(&mut WidgetPrefs)) {
        change(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

fn prefs_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(home_dir(app)?.join(".gitverse").join("widget.json"))
}

/// Missing or unreadable preferences fall back to the defaults: the widget is
/// a convenience and must never stop the app from starting.
fn read_prefs(app: &AppHandle) -> WidgetPrefs {
    prefs_path(app)
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

pub fn save_prefs(app: &AppHandle) -> Result<(), String> {
    if NATIVE {
        return Ok(());
    }
    let path = prefs_path(app)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let prefs = app.state::<WidgetState>().get();
    let contents = serde_json::to_string_pretty(&prefs).map_err(|e| e.to_string())?;
    std::fs::write(path, contents).map_err(|e| e.to_string())
}

fn height_for(profiles: usize) -> f64 {
    HEADER_HEIGHT + ROW_HEIGHT * profiles.clamp(1, MAX_ROWS) as f64 + PADDING
}

/// Create the widget window, hidden. It lives for the whole session and is only
/// ever shown or hidden, never destroyed.
pub fn create(app: &AppHandle) -> Result<(), String> {
    if NATIVE {
        // Profiles may have changed since the widget last asked for them.
        return sync(app, 0);
    }

    let prefs = read_prefs(app);
    app.state::<WidgetState>().update(|p| *p = prefs.clone());

    let builder = WebviewWindowBuilder::new(app, WIDGET, WebviewUrl::default())
        .title("GitVerse Widget")
        .inner_size(WIDTH, height_for(1))
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        // Let the first click switch profiles even when another app has focus.
        .accept_first_mouse(true)
        .focused(false)
        .visible(false);
    // Not available on macOS without private APIs.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.transparent(true);
    let window = builder.build().map_err(|e| e.to_string())?;

    // The app menu is attached to every window as a menu bar.
    #[cfg(not(target_os = "macos"))]
    window.remove_menu().map_err(|e| e.to_string())?;

    if let Some(position) = start_position(&window, &prefs) {
        window.set_position(position).map_err(|e| e.to_string())?;
    }

    let count = read_profiles(app).map(|d| d.profiles.len()).unwrap_or(0);
    sync(app, count)
}

/// The saved position if it is still on a connected screen, otherwise the top
/// right corner of the primary one.
fn start_position(window: &WebviewWindow, prefs: &WidgetPrefs) -> Option<PhysicalPosition<i32>> {
    if let Some((x, y)) = prefs.position {
        let on_screen = window.available_monitors().ok()?.iter().any(|m| {
            let (pos, size) = (m.position(), m.size());
            x >= pos.x
                && y >= pos.y
                && x < pos.x + size.width as i32
                && y < pos.y + size.height as i32
        });
        if on_screen {
            return Some(PhysicalPosition::new(x, y));
        }
    }

    let monitor = window.primary_monitor().ok()??;
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let inset = ((WIDTH + SCREEN_MARGIN) * scale) as i32;
    Some(PhysicalPosition::new(
        area.position.x + area.size.width as i32 - inset,
        area.position.y + (SCREEN_MARGIN * scale) as i32,
    ))
}

/// Bring the widget up to date after a profile change. The floating window is
/// fitted to the number of profiles; with none there is nothing to switch, so
/// it stays hidden.
pub fn sync(app: &AppHandle, profiles: usize) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    reload_native();

    let Some(window) = app.get_webview_window(WIDGET) else {
        return Ok(());
    };

    window
        .set_size(LogicalSize::new(WIDTH, height_for(profiles)))
        .map_err(|e| e.to_string())?;

    let show = app.state::<WidgetState>().get().visible && profiles > 0;
    let shown = window.is_visible().map_err(|e| e.to_string())?;
    // Only act on a change: `show` also takes keyboard focus on macOS, and this
    // runs on every profile switch.
    match (show, shown) {
        (true, false) => window.show(),
        (false, true) => window.hide(),
        _ => Ok(()),
    }
    .map_err(|e| e.to_string())
}

pub fn remember_position(app: &AppHandle, position: &PhysicalPosition<i32>) {
    app.state::<WidgetState>()
        .update(|p| p.position = Some((position.x, position.y)));
}

fn is_open(app: &AppHandle, label: &str) -> bool {
    app.get_webview_window(label)
        .is_some_and(|w| w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false))
}

#[cfg(target_os = "macos")]
fn reload_native() {
    // Defined in src-tauri/macos-widget/Reload.swift, linked by build.rs.
    extern "C" {
        fn gitverse_reload_widgets();
    }
    // SAFETY: takes no arguments and only calls WidgetCenter, from any thread.
    unsafe { gitverse_reload_widgets() }
}

/// Handle a click on a profile in the macOS widget: `gitverse://switch?id=…`.
/// Any app or web page can open such a link, so all it can do is activate a
/// profile that already exists.
#[cfg(target_os = "macos")]
pub fn open_urls(app: &AppHandle, urls: &[tauri::Url]) -> Result<(), String> {
    for url in urls {
        if url.host_str() != Some("switch") {
            continue;
        }
        let Some((_, id)) = url.query_pairs().find(|(key, _)| key == "id") else {
            continue;
        };
        if read_profiles(app)?.active_id.as_deref() == Some(&*id) {
            continue;
        }
        if let Err(e) = crate::commands::profiles::activate(app, &id) {
            show_main(app)?;
            let _ = app.emit_to(MAIN, "switch-failed", &e);
            return Err(e);
        }
    }

    // Opening the link made GitVerse the front app; give focus back.
    if !is_open(app, MAIN) {
        app.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn show_main(app: &AppHandle) -> Result<(), String> {
    // A click on the widget may have started the app without a Dock icon.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Regular)
        .map_err(|e| e.to_string())?;

    let window = app
        .get_webview_window(MAIN)
        .ok_or("the main window is not available")?;
    window.show().map_err(|e| e.to_string())?;
    window.unminimize().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}

/// Closing the main window leaves the widget running; without the widget there
/// would be nothing left on screen, so the app quits. On macOS the app stays in
/// the Dock, as usual there, which also keeps widget clicks instant.
pub fn close_main(app: &AppHandle) {
    if NATIVE || is_open(app, WIDGET) {
        if let Some(window) = app.get_webview_window(MAIN) {
            let _ = window.hide();
        }
    } else {
        app.exit(0);
    }
}

pub fn set_visible(app: &AppHandle, visible: bool) -> Result<(), String> {
    app.state::<WidgetState>().update(|p| p.visible = visible);
    save_prefs(app)?;
    sync(app, read_profiles(app)?.profiles.len())?;
    app.emit("widget-visibility", visible)
        .map_err(|e| e.to_string())?;

    // Same rule as `close_main`: don't linger with no window on screen.
    if !visible && !is_open(app, MAIN) {
        app.exit(0);
    }
    Ok(())
}

pub fn toggle(app: &AppHandle) -> Result<(), String> {
    let visible = app.state::<WidgetState>().get().visible;
    set_visible(app, !visible)
}

/// `None` on macOS, where the system decides which widgets are shown.
#[tauri::command]
pub fn get_widget_visible(app: AppHandle) -> Option<bool> {
    (!NATIVE).then(|| app.state::<WidgetState>().get().visible)
}

#[tauri::command]
pub fn set_widget_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    set_visible(&app, visible)
}

#[tauri::command]
pub fn open_main_window(app: AppHandle) -> Result<(), String> {
    show_main(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_grows_with_profiles_then_caps() {
        assert_eq!(height_for(0), height_for(1));
        assert_eq!(height_for(3) - height_for(2), ROW_HEIGHT);
        assert_eq!(height_for(50), height_for(MAX_ROWS));
    }

    #[test]
    fn prefs_default_to_visible() {
        assert!(WidgetPrefs::default().visible);
        let prefs: WidgetPrefs = serde_json::from_str("{}").unwrap();
        assert!(prefs.visible && prefs.position.is_none());
    }
}
