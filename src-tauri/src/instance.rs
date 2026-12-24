//! One running copy of GitVerse on macOS.
//!
//! A click in the widget can start a second copy even though GitVerse is
//! already open, and the link that says which profile to use is delivered only
//! to that copy. So it hands the link to the first one and quits.
//! (tauri-plugin-single-instance quits before the link arrives, losing it.)

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use tauri::{AppHandle, Url};

use crate::commands::widget;

/// In the per-user temporary folder, which other users can't read.
fn socket_path(app: &AppHandle) -> PathBuf {
    std::env::temp_dir().join(format!("{}.sock", app.config().identifier))
}

/// Become the running copy. Returns `false` if there already is one.
pub fn claim(app: &AppHandle) -> Result<bool, String> {
    let path = socket_path(app);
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
            // An empty connection is only `claim` checking for a running copy.
            if stream.read_to_string(&mut message).is_err() || message.is_empty() {
                continue;
            }
            let urls = parse(&message);
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                crate::log_err(if urls.is_empty() {
                    widget::show_main(&handle)
                } else {
                    widget::open_urls(&handle, &urls)
                });
            });
        }
    });
    Ok(true)
}

/// Pass links to the running copy; with none, it shows its main window.
pub fn forward(app: &AppHandle, urls: &[Url]) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket_path(app)).map_err(|e| e.to_string())?;
    stream
        .write_all(message(urls).as_bytes())
        .map_err(|e| e.to_string())
}

/// One link per line, ending with an empty line so it is never empty itself.
fn message(urls: &[Url]) -> String {
    let mut message: String = urls.iter().map(|url| format!("{url}\n")).collect();
    message.push('\n');
    message
}

fn parse(message: &str) -> Vec<Url> {
    message.lines().filter_map(|l| Url::parse(l).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_survive_the_trip() {
        let urls = vec![Url::parse("gitverse://switch?id=a%20b").unwrap()];
        assert_eq!(parse(&message(&urls)), urls);
        assert!(!message(&[]).is_empty());
        assert!(parse(&message(&[])).is_empty());
    }
}
