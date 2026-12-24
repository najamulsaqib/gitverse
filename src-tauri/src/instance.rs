//! GitVerse on macOS as seen from outside its own process: switching profiles
//! for the widget without opening the app, and keeping to one running copy.
//!
//! Clicking a profile in the widget runs `gitverse --switch <id>` (see
//! macos-widget/Switcher), which does the switch, tells the running copy, if
//! there is one, and quits without ever showing up in the Dock.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use tauri::AppHandle;

use crate::commands::{profiles, widget};

/// Sent to the running copy: bring the main window to the front.
pub const SHOW: &str = "show";
/// Sent to the running copy: the saved profiles changed.
const PROFILES_CHANGED: &str = "profiles-changed";

/// In the per-user temporary folder, which other users can't read.
fn socket_path() -> PathBuf {
    std::env::temp_dir().join("com.gitverse.app.sock")
}

/// The profile in `gitverse --switch <id>`.
pub fn switch_requested() -> Option<String> {
    let mut args = std::env::args().skip(1);
    (args.next()? == "--switch").then(|| args.next()).flatten()
}

pub fn switch(id: &str) -> Result<(), String> {
    profiles::activate(id)?;
    // Fails when GitVerse isn't running, and then nothing needs updating.
    let _ = send(PROFILES_CHANGED);
    Ok(())
}

/// Become the running copy. Returns `false` if there already is one.
pub fn claim(app: &AppHandle) -> Result<bool, String> {
    let path = socket_path();
    if UnixStream::connect(&path).is_ok() {
        return Ok(false);
    }

    // Left behind by a copy that has quit.
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).map_err(|e| e.to_string())?;

    let app = app.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut message = String::new();
            if stream.read_to_string(&mut message).is_err() {
                continue;
            }
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || crate::log_err(receive(&handle, &message)));
        }
    });
    Ok(true)
}

/// Send a message to the running copy.
pub fn send(message: &str) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket_path()).map_err(|e| e.to_string())?;
    stream
        .write_all(message.as_bytes())
        .map_err(|e| e.to_string())
}

fn receive(app: &AppHandle, message: &str) -> Result<(), String> {
    match message {
        SHOW => widget::show_main(app),
        PROFILES_CHANGED => profiles::announce(app, &profiles::read_profiles()?),
        // An empty connection is only `claim` checking for a running copy.
        _ => Ok(()),
    }
}
