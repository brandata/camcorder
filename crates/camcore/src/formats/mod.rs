//! Camera formats.
//!
//! To support a new camera, implement [`CameraFormat`] and add it to
//! [`registry`]. Nothing else in the app needs to change.

pub mod moi;

use chrono::{DateTime, Local, NaiveDateTime};
use serde::Serialize;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Where a clip's recording time came from. The UI flags `File` as less reliable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeSource {
    /// The camera's own metadata (sidecar file).
    Camera,
    /// The file's modified time — used only when the camera left no metadata.
    File,
}

impl TimeSource {
    pub fn as_str(self) -> &'static str {
        match self {
            TimeSource::Camera => "camera",
            TimeSource::File => "file",
        }
    }
}

/// One recording found on a card, before import.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceClip {
    pub video: PathBuf,
    pub sidecars: Vec<PathBuf>,
    pub recorded_at: NaiveDateTime,
    pub time_source: TimeSource,
    pub duration_ms: Option<u64>,
    pub size: u64,
    pub format: &'static str,
}

impl SourceClip {
    /// Cheap identity used to skip clips that are already in the library
    /// without reading the whole file again.
    pub fn fingerprint(&self) -> String {
        format!("{}|{}", self.recorded_at.format("%Y-%m-%dT%H:%M:%S%.3f"), self.size)
    }
}

pub trait CameraFormat: Send + Sync {
    /// Stable id stored in the library ("mod", "tod", …).
    fn id(&self) -> &'static str;
    /// Human name for the UI.
    fn label(&self) -> &'static str;
    /// All recordings of this format under `root` (a card, drive or folder).
    fn scan(&self, root: &Path) -> Vec<SourceClip>;
}

pub fn registry() -> Vec<Box<dyn CameraFormat>> {
    vec![
        Box::new(SdVideo {
            id: "mod",
            label: "Panasonic / JVC (MOD)",
            video_ext: "MOD",
        }),
        Box::new(SdVideo {
            id: "tod",
            label: "JVC Everio HD (TOD)",
            video_ext: "TOD",
        }),
    ]
}

/// Scan `root` with every known format; returns the clips sorted by time.
pub fn scan_all(root: &Path) -> Vec<SourceClip> {
    let mut clips: Vec<SourceClip> = registry().iter().flat_map(|f| f.scan(root)).collect();
    clips.sort_by_key(|c| c.recorded_at);
    clips
}

/// `SD_VIDEO/PRGxxx/MOVxxx.MOD` (+ `.MOI`) — Panasonic SDR/HDD and JVC Everio
/// standard-definition cameras; JVC Everio HD uses the same layout with `.TOD`.
struct SdVideo {
    id: &'static str,
    label: &'static str,
    video_ext: &'static str,
}

impl CameraFormat for SdVideo {
    fn id(&self) -> &'static str {
        self.id
    }
    fn label(&self) -> &'static str {
        self.label
    }

    fn scan(&self, root: &Path) -> Vec<SourceClip> {
        WalkDir::new(root)
            .max_depth(5)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file() && has_ext(e.path(), self.video_ext))
            .filter_map(|e| self.read_clip(e.path()))
            .collect()
    }
}

impl SdVideo {
    fn read_clip(&self, video: &Path) -> Option<SourceClip> {
        let meta = std::fs::metadata(video).ok()?;
        let sidecar = ["MOI", "moi", "TOI", "toi"]
            .iter()
            .map(|ext| video.with_extension(ext))
            .find(|p| p.is_file());
        let info = sidecar
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| moi::parse(&b));

        let (recorded_at, time_source, duration_ms) = match &info {
            Some(i) => (i.recorded_at, TimeSource::Camera, Some(i.duration_ms as u64)),
            None => {
                let modified: DateTime<Local> = meta.modified().ok()?.into();
                (modified.naive_local(), TimeSource::File, None)
            }
        };
        Some(SourceClip {
            video: video.to_path_buf(),
            sidecars: sidecar.into_iter().collect(),
            recorded_at,
            time_source,
            duration_ms,
            size: meta.len(),
            format: self.id,
        })
    }
}

pub(crate) fn has_ext(p: &Path, ext: &str) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

pub fn label_for(id: &str) -> &'static str {
    registry()
        .into_iter()
        .find(|f| f.id() == id)
        .map(|f| f.label())
        .unwrap_or("Unknown camera")
}
