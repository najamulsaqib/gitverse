use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub name: String,
    pub handle: String,
    pub email: String,
    pub color: String,
    #[serde(default)]
    pub icon: String,
    pub host: String,
    pub key: String,
    pub fp: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesData {
    pub profiles: Vec<Profile>,
    pub active_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyInfo {
    pub name: String,
    pub key_type: String,
    pub public_key: String,
    pub comment: String,
    pub fingerprint: String,
}

/// Desktop widget preferences, stored in `~/.gitverse/widget.json`. `position`
/// is in physical pixels; `None` until the widget has been placed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WidgetPrefs {
    pub visible: bool,
    pub position: Option<(i32, i32)>,
}

impl Default for WidgetPrefs {
    fn default() -> Self {
        Self {
            visible: true,
            position: None,
        }
    }
}
