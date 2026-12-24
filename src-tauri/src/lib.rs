mod commands;
#[cfg(target_os = "macos")]
mod instance;
mod models;

// On macOS, pressing Escape while the window is in native fullscreen sends
// `cancelOperation:` up the responder chain, which AppKit handles by exiting
// fullscreen — before the keystroke ever reaches the webview, so JS can't stop
// it. Override `cancelOperation:` on the window's class with a no-op to swallow
// the Escape and keep the app fullscreen.
#[cfg(target_os = "macos")]
fn keep_fullscreen_on_escape(window: &tauri::WebviewWindow) {
    use objc2::ffi::{class_addMethod, object_getClass};
    use objc2::runtime::{AnyObject, Sel};
    use objc2::sel;

    extern "C-unwind" fn cancel_operation(
        _this: *mut AnyObject,
        _cmd: Sel,
        _sender: *mut AnyObject,
    ) {
    }

    let Ok(ns_window) = window.ns_window() else {
        return;
    };
    #[allow(deprecated)]
    unsafe {
        let class = object_getClass(ns_window as *const AnyObject);
        if class.is_null() {
            return;
        }
        let imp: unsafe extern "C-unwind" fn() = std::mem::transmute(
            cancel_operation as extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject),
        );
        class_addMethod(
            class as *mut _,
            sel!(cancelOperation:),
            imp,
            c"v@:@".as_ptr(),
        );
    }
}

/// Build GitVerse's native application menu. Custom entries are handled in
/// `on_menu_event`; the predefined items (clipboard, window controls) are
/// handled natively by the OS.
fn build_menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};

    let about = AboutMetadata {
        name: Some("GitVerse".into()),
        version: Some(env!("CARGO_PKG_VERSION").into()),
        comments: Some(
            "Manage multiple git identities (SSH keypairs) and switch between \
             them from a desktop widget. Local-only: no cloud, no login, no telemetry, no AI."
                .into(),
        ),
        authors: Some(vec!["GitVerse contributors".into()]),
        copyright: Some(format!(
            "Copyright © {} GitVerse contributors",
            time::OffsetDateTime::now_utc().year()
        )),
        license: Some("MIT".into()),
        ..Default::default()
    };

    let app_menu = Submenu::with_items(
        app,
        "GitVerse",
        true,
        &[
            &PredefinedMenuItem::about(app, Some("About GitVerse"), Some(about))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some("Hide GitVerse"))?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, Some("Quit GitVerse"))?,
        ],
    )?;

    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &MenuItem::with_id(
                app,
                "add-identity",
                "Add Identity…",
                true,
                Some("CmdOrCtrl+Shift+I"),
            )?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;

    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[&PredefinedMenuItem::fullscreen(app, None)?],
    )?;
    if !commands::widget::NATIVE {
        view_menu.prepend_items(&[
            &MenuItem::with_id(
                app,
                "toggle-widget",
                "Show/Hide Desktop Widget",
                true,
                Some("CmdOrCtrl+Shift+W"),
            )?,
            &PredefinedMenuItem::separator(app)?,
        ])?;
    }

    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;

    Menu::with_items(
        app,
        &[&app_menu, &file_menu, &edit_menu, &view_menu, &window_menu],
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use commands::widget;
    use tauri::{Emitter, Manager, RunEvent, WindowEvent};

    let builder = tauri::Builder::default();
    // Must be the first plugin. Relaunching while only the widget is open
    // brings the main window back instead of starting a second copy. macOS has
    // its own version of this, see instance.rs.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        log_err(widget::show_main(app));
    }));

    let app = builder
        .plugin(tauri_plugin_opener::init())
        .menu(build_menu)
        .on_menu_event(|app, event| match event.id().0.as_str() {
            "toggle-widget" => log_err(widget::toggle(app)),
            // The wizard lives in the main window, which may be hidden.
            "add-identity" => {
                log_err(widget::show_main(app));
                let _ = app.emit_to(widget::MAIN, "add-identity", ());
            }
            _ => {}
        })
        .manage(widget::WidgetState::default())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window(widget::MAIN) {
                keep_fullscreen_on_escape(&window);
            }
            log_err(widget::create(app.handle()));
            // On macOS this waits until we know why the app was started (below).
            #[cfg(not(target_os = "macos"))]
            log_err(widget::show_main(app.handle()));
            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match (window.label(), event) {
                (widget::MAIN, WindowEvent::CloseRequested { api, .. }) => {
                    api.prevent_close();
                    widget::close_main(app);
                }
                (widget::WIDGET, WindowEvent::CloseRequested { api, .. }) => {
                    api.prevent_close();
                    log_err(widget::set_visible(app, false));
                }
                (widget::WIDGET, WindowEvent::Moved(position)) => {
                    widget::remember_position(app, position);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::ssh::generate_ssh_key,
            commands::ssh::list_ssh_keys,
            commands::profiles::get_profiles,
            commands::profiles::add_profile,
            commands::profiles::update_profile,
            commands::profiles::remove_profile,
            commands::profiles::set_active_profile,
            widget::get_widget_visible,
            widget::set_widget_visible,
            widget::open_main_window,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    // Set when a click on the macOS widget started the app.
    #[cfg(target_os = "macos")]
    let mut started_by_widget = false;
    // If claiming fails, carry on: a second copy beats an app that won't open.
    #[cfg(target_os = "macos")]
    let first_copy = instance::claim(app.handle()).unwrap_or_else(|e| {
        log_err(Err(e));
        true
    });

    app.run(move |app, event| match event {
        RunEvent::Exit => log_err(widget::save_prefs(app)),
        // Another copy is already running: hand over what this one was opened
        // for. `Opened`, if there is a link, comes before `Ready`.
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } if !first_copy => {
            started_by_widget = true;
            log_err(instance::forward(app, &urls));
            app.exit(0);
        }
        #[cfg(target_os = "macos")]
        RunEvent::Ready if !first_copy && !started_by_widget => {
            log_err(instance::forward(app, &[]));
            app.exit(0);
        }
        // The window starts hidden (see tauri.conf.json) so that switching from
        // the widget doesn't pop it open.
        #[cfg(target_os = "macos")]
        RunEvent::Ready if !started_by_widget => log_err(widget::show_main(app)),
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => {
            started_by_widget = true;
            log_err(widget::open_urls(app, &urls));
        }
        // Clicking the Dock icon with no window open.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => log_err(widget::show_main(app)),
        _ => {}
    });
}

/// Report a failure that has no window to surface in.
fn log_err(result: Result<(), String>) {
    if let Err(e) = result {
        eprintln!("{e}");
    }
}
