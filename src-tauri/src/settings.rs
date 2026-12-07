use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub library_dir: PathBuf,
    pub backup_dir: Option<PathBuf>,
    pub stamp_style: String,
    pub clock_offset_minutes: i64,
    /// Add date stamps straight after importing.
    pub convert_after_import: bool,
    pub workers: usize,
}

impl Default for Settings {
    fn default() -> Self {
        let videos = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|h| PathBuf::from(h).join("Videos"))
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            library_dir: videos.join("Camcorder"),
            backup_dir: None,
            stamp_style: camcore::stamp::DEFAULT_STYLE.into(),
            clock_offset_minutes: 0,
            convert_after_import: true,
            workers: camcore::convert::ConvertSettings::default().workers,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }
}
