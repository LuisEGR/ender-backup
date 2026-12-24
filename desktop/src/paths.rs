//! Where the server and this app keep their settings.

use std::env;
use std::path::{Path, PathBuf};

/// The server's config.json (where Go's os.UserConfigDir puts it, or ENDER_BACKUP_CONFIG).
pub fn server_config() -> PathBuf {
    if let Some(path) = env::var_os("ENDER_BACKUP_CONFIG").filter(|p| !p.is_empty()) {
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
    settings_dir(&dir).join("config.json")
}

/// Earlier versions called the folder photo-backup. The server moves it to the new name when
/// it starts, unless there's one already: until then ours go in the old one, not to get in its way.
fn settings_dir(base: &Path) -> PathBuf {
    let (dir, legacy) = (base.join("ender-backup"), base.join("photo-backup"));
    if !dir.exists() && legacy.exists() { legacy } else { dir }
}

/// A file of this app's own, next to the server's config.json.
pub fn beside_server_config(name: &str) -> PathBuf {
    server_config().with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_the_new_folder_for_the_server_to_make() {
        let base = env::temp_dir().join(format!("ender-paths-{}", std::process::id()));
        assert_eq!(settings_dir(&base), base.join("ender-backup"));
        std::fs::create_dir_all(base.join("photo-backup")).unwrap();
        assert_eq!(settings_dir(&base), base.join("photo-backup"));
        std::fs::create_dir_all(base.join("ender-backup")).unwrap();
        assert_eq!(settings_dir(&base), base.join("ender-backup"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
