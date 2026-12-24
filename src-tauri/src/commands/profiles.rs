use std::path::PathBuf;

use tauri::Emitter;

use crate::commands::config::apply_identity;
use crate::commands::ssh::home_dir;
use crate::commands::widget;
use crate::models::{Profile, ProfilesData};

fn profiles_path() -> Result<PathBuf, String> {
    let dir = home_dir()?.join(".gitverse");

    if !dir.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }

    Ok(dir.join("profiles.json"))
}

pub(crate) fn read_profiles() -> Result<ProfilesData, String> {
    let path = profiles_path()?;

    if !path.exists() {
        return Ok(ProfilesData::default());
    }

    let contents = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    serde_json::from_str(&contents).map_err(|e| e.to_string())
}

fn save_profiles(data: &ProfilesData) -> Result<(), String> {
    let path = profiles_path()?;
    let contents = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    std::fs::write(&path, contents).map_err(|e| e.to_string())
}

fn write_profiles(app: &tauri::AppHandle, data: &ProfilesData) -> Result<(), String> {
    save_profiles(data)?;
    announce(app, data)
}

/// Bring every window up to date with the saved profiles: the main window and
/// the widget both render from the `profiles-changed` payload.
pub fn announce(app: &tauri::AppHandle, data: &ProfilesData) -> Result<(), String> {
    app.emit("profiles-changed", data)
        .map_err(|e| e.to_string())?;
    widget::sync(app, data.profiles.len())
}

#[tauri::command]
pub fn get_profiles() -> Result<ProfilesData, String> {
    read_profiles()
}

#[tauri::command]
pub fn add_profile(app: tauri::AppHandle, profile: Profile) -> Result<ProfilesData, String> {
    let mut data = read_profiles()?;

    if data.profiles.iter().any(|p| p.id == profile.id) {
        return Err(format!(
            "a profile with id \"{}\" already exists",
            profile.id
        ));
    }

    let is_first = data.profiles.is_empty();
    data.profiles.push(profile.clone());

    if is_first {
        data.active_id = Some(profile.id.clone());
        apply_identity(&profile)?;
    }

    write_profiles(&app, &data)?;

    Ok(data)
}

#[tauri::command]
pub fn update_profile(app: tauri::AppHandle, profile: Profile) -> Result<ProfilesData, String> {
    let mut data = read_profiles()?;

    let index = data
        .profiles
        .iter()
        .position(|p| p.id == profile.id)
        .ok_or_else(|| format!("no profile with id \"{}\"", profile.id))?;

    data.profiles[index] = profile.clone();

    if data.active_id.as_deref() == Some(profile.id.as_str()) {
        apply_identity(&profile)?;
    }

    write_profiles(&app, &data)?;

    Ok(data)
}

#[tauri::command]
pub fn remove_profile(app: tauri::AppHandle, id: String) -> Result<ProfilesData, String> {
    let mut data = read_profiles()?;

    let index = data
        .profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| format!("no profile with id \"{id}\""))?;

    data.profiles.remove(index);

    if data.active_id.as_deref() == Some(id.as_str()) {
        data.active_id = None;
    }

    write_profiles(&app, &data)?;

    Ok(data)
}

#[tauri::command]
pub fn set_active_profile(app: tauri::AppHandle, id: String) -> Result<ProfilesData, String> {
    let data = activate(&id)?;
    announce(&app, &data)?;
    Ok(data)
}

/// Switch to a profile and save it as the active one. Works without the app
/// running; if it is, `announce` has to follow.
pub fn activate(id: &str) -> Result<ProfilesData, String> {
    let mut data = read_profiles()?;

    let profile = data
        .profiles
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no profile with id \"{id}\""))?
        .clone();

    data.active_id = Some(id.to_string());

    apply_identity(&profile)?;

    save_profiles(&data)?;

    Ok(data)
}
