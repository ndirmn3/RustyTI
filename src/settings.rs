use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub send_to_archive: bool,
    pub auto_update: bool,
    pub last_update_check: u64,
    pub cedev: String,
    pub zoom: u8,
    pub backup_dir: String,
    pub show_preview: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            theme: Theme::System,
            send_to_archive: true,
            auto_update: true,
            last_update_check: 0,
            cedev: String::new(),
            zoom: 2,
            backup_dir: crate::data_dir().join("Backups").to_string_lossy().into_owned(),
            show_preview: true,
        }
    }
}

fn path() -> PathBuf {
    crate::data_dir().join("settings.json")
}

impl Settings {
    #[cfg(target_arch = "wasm32")]
    pub fn load() -> Settings {
        crate::web::load("rustyti-settings").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    #[cfg(target_arch = "wasm32")]
    pub fn save(&self) {
        crate::web::store("rustyti-settings", &serde_json::to_string(self).unwrap_or_default());
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load() -> Settings {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self) {
        let _ = std::fs::create_dir_all(crate::data_dir());
        let tmp = path().with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(tmp, path());
        }
    }

    /// The CEdev folder: the one set in Settings, else the CEDEV environment variable, else C:\CEdev.
    pub fn cedev_dir(&self) -> Option<PathBuf> {
        [Some(self.cedev.clone()), std::env::var("CEDEV").ok(), Some("C:\\CEdev".into())]
            .into_iter()
            .flatten()
            .map(PathBuf::from)
            .find(|p| !p.as_os_str().is_empty() && p.join("bin").is_dir())
    }
}
