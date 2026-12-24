//! The server's local API (server/ui.go), as the settings page uses it.

use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// Everything the window shows, from GET /ui/state. Fields a different server version
/// doesn't send keep their defaults.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct State {
    pub name: String,
    pub dest: String,
    pub port: u16,
    #[serde(deserialize_with = "or_default")]
    pub hosts: Vec<String>,
    pub device_folders: bool,
    pub album_folders: bool,
    pub folder_bytes: i64,
    pub disk_total: u64,
    pub disk_free: u64,
    pub library: Library,
    pub originals_wanted: i64,
    pub originals_wanted_bytes: i64,
    pub version: String,
    pub os: String,
    #[serde(deserialize_with = "or_default")]
    pub recent: Vec<RecentFile>,
    pub language: String,
    pub language_setting: String,
    #[serde(deserialize_with = "or_default")]
    pub languages: Vec<String>,
    pub system_language: String,
    pub warning: String,
    pub indexing: bool,
    pub indexed: i64,
    pub favorites: i64,
    pub drive: Drive,
    pub compress: Compress,
    pub conversion: Conversion,
    pub video_reason: String,
    #[serde(deserialize_with = "or_default")]
    pub photo_levels: Vec<Level>,
    #[serde(deserialize_with = "or_default")]
    pub video_levels: Vec<Level>,
    pub pair_url: String,
    pub config_path: String,
    #[serde(deserialize_with = "or_default")]
    pub devices: Vec<Device>,
    #[serde(deserialize_with = "or_default")]
    pub events: Vec<LogEvent>,
    #[serde(deserialize_with = "or_default")]
    pub pair_requests: Vec<PairRequest>,
}

/// Go sends an empty list as null.
fn or_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    d: D,
) -> std::result::Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Library {
    pub photos: MediaCount,
    pub videos: MediaCount,
    pub photo_copies: CopyCount,
    pub video_copies: CopyCount,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MediaCount {
    pub count: i64,
    pub bytes: i64,
    pub copy_bytes: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CopyCount {
    pub count: i64,
    pub before: i64,
    pub after: i64,
    pub removed: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RecentFile {
    pub name: String,
    pub size: i64,
    pub at: i64,
    pub device: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Drive {
    pub name: String,
    pub connection: String,
    pub write_speed: f64,
    pub testing: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Compress {
    pub compress: bool,
    pub format: String,
    pub photo_level: String,
    pub remove_originals: bool,
    pub compress_videos: bool,
    pub video_level: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Conversion {
    pub converted: i64,
    pub remaining: i64,
    pub failed: i64,
    pub not_smaller: i64,
    pub kept_full: i64,
    pub removed: i64,
    pub saved_bytes: i64,
    pub src_bytes: i64,
    pub progress: Option<Progress>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub active: bool,
    pub done: i64,
    pub total: i64,
    pub items: Vec<ProgressItem>,
    pub eta_seconds: Option<i64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProgressItem {
    pub name: String,
    pub kind: String,
    pub percent: f32,
    pub phase: String,
}

impl ProgressItem {
    pub fn is_video(&self) -> bool {
        self.kind == "video"
    }
}

/// A quality level for photos or videos (server/levels.go).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Level {
    pub id: String,
    pub label: String,
    pub description: String,
    pub ssimulacra2: f64,
    pub typical_size: TypicalSize,
    pub by_camera: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TypicalSize {
    pub heic: i64,
    pub jpeg: i64,
    pub png: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// The folder it saves to: its own, or the default one.
    pub dest: String,
    pub own_dest: bool,
    pub dest_warning: String,
    pub assets: i64,
    pub deleted: i64,
    pub last_seen_unix: i64,
    pub last_backup: i64,
    /// "uploading", "connected" or "away".
    pub state: String,
    pub current: String,
    pub session_items: i64,
    pub session_bytes: i64,
    pub receiving_bytes: i64,
    pub library_done: i64,
    pub library_total: i64,
    /// What this computer holds of the phone, whoever sent it.
    pub photos: i64,
    pub videos: i64,
    pub photo_bytes: i64,
    pub video_bytes: i64,
    pub compressed_photos: i64,
    pub compressed_videos: i64,
    pub compressed_photo_bytes: i64,
    pub compressed_video_bytes: i64,
    /// What's on the phone, if its app says.
    pub phone: Option<PhoneMedia>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PhoneMedia {
    pub photos: i64,
    pub videos: i64,
    pub photo_bytes: Option<i64>,
    pub video_bytes: Option<i64>,
}

impl Device {
    pub fn title(&self) -> &str {
        if self.name.is_empty() { "iPhone" } else { &self.name }
    }

    pub fn is_away(&self) -> bool {
        self.state.is_empty() || self.state == "away"
    }

    /// How much of the phone's library is on this computer, 0 to 1 (None: the phone hasn't
    /// said). By size, like the jar in the phone's app, so it rises with each file of a
    /// backup in progress; by count for app versions that don't send sizes.
    pub fn backed_up(&self) -> Option<f32> {
        let phone = self.phone.clone().unwrap_or_default();
        let bytes = phone.photo_bytes.unwrap_or(0) + phone.video_bytes.unwrap_or(0);
        let (done, total) = if bytes > 0 {
            (self.photo_bytes + self.video_bytes + self.receiving_bytes, bytes)
        } else {
            (self.library_done, self.library_total)
        };
        (total > 0).then(|| {
            // Neither end is reached by rounding.
            if done >= total {
                1.
            } else if done > 0 {
                (done as f32 / total as f32).clamp(0.01, 0.99)
            } else {
                0.
            }
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct LogEvent {
    pub seq: i64,
    pub time: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PairRequest {
    pub id: String,
    pub device_name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PendingPairs {
    #[serde(deserialize_with = "or_default")]
    pub requests: Vec<PairRequest>,
}

/// What the Save button sends to POST /ui/settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Settings {
    pub dest: String,
    pub name: String,
    pub device_folders: bool,
    pub album_folders: bool,
    pub compress: bool,
    pub format: String,
    pub photo_level: String,
    pub remove_originals: bool,
    pub compress_videos: bool,
    pub video_level: String,
}

impl From<&State> for Settings {
    fn from(s: &State) -> Self {
        let c = s.compress.clone();
        Settings {
            dest: s.dest.clone(),
            name: s.name.clone(),
            device_folders: s.device_folders,
            album_folders: s.album_folders,
            compress: c.compress,
            format: if c.format.is_empty() { "avif".into() } else { c.format },
            photo_level: c.photo_level,
            remove_originals: c.remove_originals,
            compress_videos: c.compress_videos,
            video_level: c.video_level,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Restored {
    pub count: i64,
    pub bytes: i64,
}

/// Talks to the server. Calls block: use them from a background task.
#[derive(Clone)]
pub struct Client {
    base: String,
    agent: ureq::Agent,
}

type Result<T> = std::result::Result<T, String>;

impl Client {
    /// `url` is the settings page's address, as the server printed it.
    pub fn new(url: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .proxy(None) // the server is on this computer, whatever HTTP_PROXY says
            .timeout_connect(Some(Duration::from_secs(5)))
            .build()
            .new_agent();
        // Not "localhost": on Windows that tries IPv6 first and can take a while to give up.
        let base = url.trim().trim_end_matches('/').replace("//localhost", "//127.0.0.1");
        Client { base, agent }
    }

    pub fn state(&self) -> Result<State> {
        let request = self.agent.get(format!("{}/ui/state", self.base));
        read(request.config().timeout_global(Some(Duration::from_secs(20))).build().call())
    }

    /// The pairing code as a PNG, in the theme's colours.
    pub fn qr(&self, dark: bool) -> Result<Vec<u8>> {
        let theme = if dark { "dark" } else { "light" };
        let mut response = self
            .agent
            .get(format!("{}/ui/qr.png?theme={theme}", self.base))
            .call()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.status().to_string());
        }
        response.body_mut().read_to_vec().map_err(|e| e.to_string())
    }

    fn post<T: DeserializeOwned>(&self, path: &str, body: impl Serialize) -> Result<T> {
        read(self.agent.post(format!("{}{path}", self.base)).send_json(body))
    }

    pub fn save(&self, settings: &Settings) -> Result<()> {
        self.post::<Value>("/ui/settings", settings).map(drop)
    }

    /// A POST with nothing to say but the action: rescan, speedtest, open-folder, new-token.
    pub fn act(&self, action: &str) -> Result<()> {
        self.post::<Value>(&format!("/ui/{action}"), json!({})).map(drop)
    }

    pub fn set_language(&self, code: &str) -> Result<()> {
        self.post::<Value>("/ui/language", json!({ "language": code })).map(drop)
    }

    pub fn restore_originals(&self) -> Result<Restored> {
        self.post("/ui/restore-originals", json!({}))
    }

    pub fn decide_pair(&self, id: &str, approve: bool) -> Result<()> {
        let action = if approve { "approve" } else { "deny" };
        self.post::<Value>(&format!("/ui/pair/{action}"), json!({ "id": id })).map(drop)
    }

    /// The phones waiting for an answer. Asking also tells the server that this app shows
    /// them, so it doesn't open a dialog of its own.
    pub fn pending_pairs(&self) -> Result<Vec<PairRequest>> {
        let request = self.agent.get(format!("{}/ui/pair/pending?desktop=1", self.base));
        let answer = request.config().timeout_global(Some(Duration::from_secs(3))).build().call();
        read::<PendingPairs>(answer).map(|p| p.requests)
    }

    /// Makes a phone save to a folder of its own, or to the default one (`dest` empty).
    pub fn set_device_folder(&self, id: &str, dest: &str) -> Result<()> {
        self.post::<Value>("/ui/device-folder", json!({ "id": id, "dest": dest })).map(drop)
    }

    /// The server's own folder dialog, for desktops without a file chooser portal.
    pub fn pick_folder(&self, start: &str) -> Result<Option<String>> {
        let picked: Value = self.post("/ui/pick-folder", json!({ "start": start }))?;
        Ok(picked["path"].as_str().map(String::from))
    }
}

fn read<T: DeserializeOwned>(
    response: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<T> {
    let mut response = response.map_err(|e| e.to_string())?;
    let status = response.status();
    let body = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if !status.is_success() {
        let error =
            serde_json::from_str::<Value>(&body).ok().and_then(|v| v["error"].as_str().map(String::from));
        return Err(error.unwrap_or_else(|| status.to_string()));
    }
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_tolerates_nulls_and_missing_fields() {
        let s: State = serde_json::from_str(
            r#"{"name":"PC","hosts":null,"devices":null,"conversion":{"progress":{"active":true,"items":[{"name":"a","kind":"photo"}]}},"something_new":1}"#,
        )
        .unwrap();
        assert_eq!(s.name, "PC");
        assert!(s.hosts.is_empty() && s.devices.is_empty());
        assert_eq!(s.conversion.progress.unwrap().items[0].percent, 0.0);
    }

    #[test]
    fn share_backed_up() {
        let device = |json: &str| serde_json::from_str::<Device>(json).unwrap();
        assert_eq!(device("{}").backed_up(), None);
        assert_eq!(device(r#"{"library_done":1,"library_total":4}"#).backed_up(), Some(0.25));
        let by_size =
            r#"{"library_done":4,"library_total":4,"video_bytes":999,"phone":{"video_bytes":1000}}"#;
        assert_eq!(device(by_size).backed_up(), Some(0.99));
        let done = r#"{"photo_bytes":900,"receiving_bytes":200,"phone":{"photo_bytes":1000}}"#;
        assert_eq!(device(done).backed_up(), Some(1.));
        assert_eq!(device(r#"{"phone":{"photo_bytes":1000}}"#).backed_up(), Some(0.));
    }

    #[test]
    fn local_address() {
        assert_eq!(Client::new("http://localhost:8765/\n").base, "http://127.0.0.1:8765");
    }
}
