//! Find plugged-in cameras among mounted drives (Windows, macOS, Linux).

use serde::Serialize;
use std::path::{Path, PathBuf};
use sysinfo::Disks;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Camera {
    pub root: PathBuf,
    pub name: String,
    pub clip_count: usize,
}

/// Folder names cameras put at the top of their card or drive.
const MARKERS: &[&str] = &["SD_VIDEO"];
const VIDEO_EXTS: &[&str] = &["MOD", "TOD"];

pub fn find_cameras() -> Vec<Camera> {
    let Ok(disks) = Disks::new_with_refreshed_list() else { return vec![] };
    let mut out: Vec<Camera> = vec![];
    for d in disks.iter() {
        let mount = d.mount_point();
        if out.iter().any(|c| c.root == mount) {
            continue;
        }
        if let Some(count) = camera_clip_count(mount) {
            let label = d.name().to_string_lossy().trim().to_string();
            let name = if label.is_empty() || label.starts_with("/dev") {
                mount.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Camera".into())
            } else {
                label
            };
            out.push(Camera { root: mount.to_path_buf(), name, clip_count: count });
        }
    }
    out
}

/// `Some(clip count)` if `root` looks like a camera card or drive.
pub fn camera_clip_count(root: &Path) -> Option<usize> {
    let entries = std::fs::read_dir(root).ok()?;
    let marker = entries
        .filter_map(|e| e.ok())
        .find(|e| MARKERS.iter().any(|m| e.file_name().to_string_lossy().eq_ignore_ascii_case(m)))?;
    Some(
        WalkDir::new(marker.path())
            .max_depth(3)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| VIDEO_EXTS.iter().any(|x| crate::formats::has_ext(e.path(), x)))
            .count(),
    )
}
