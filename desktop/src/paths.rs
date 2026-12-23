//! Where the server and this app keep their settings.

use std::env;
use std::path::PathBuf;

/// The server's config.json (where Go's os.UserConfigDir puts it, or PHOTO_BACKUP_CONFIG).
pub fn server_config() -> PathBuf {
    if let Some(path) = env::var_os("PHOTO_BACKUP_CONFIG").filter(|p| !p.is_empty()) {
        return path.into();
    }
    let home = || PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let dir = if cfg!(windows) {
        env::var_os("APPDATA").unwrap_or_default().into()
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support")
    } else {
        match env::var_os("XDG_CONFIG_HOME").filter(|p| !p.is_empty()) {
            Some(dir) => dir.into(),
            None => home().join(".config"),
        }
    };
    dir.join("photo-backup").join("config.json")
}

/// A file of this app's own, next to the server's config.json.
pub fn beside_server_config(name: &str) -> PathBuf {
    server_config().with_file_name(name)
}
