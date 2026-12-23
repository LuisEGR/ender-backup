//! What this window remembers between runs: theme, "Advanced", size and position.

use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub dark: bool,
    pub advanced: bool,
    /// x, y, width, height of the window when it was last closed.
    pub window: Option<[f32; 4]>,
    pub maximized: bool,
}

impl Prefs {
    pub fn load() -> Self {
        std::fs::read_to_string(paths::beside_server_config("desktop.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Saving is best effort: losing the theme isn't worth interrupting anyone.
    pub fn save(&self) {
        let path = paths::beside_server_config("desktop.json");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}
