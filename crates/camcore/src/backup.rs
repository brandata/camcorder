//! Mirror the library to a backup folder. Adds and updates; never deletes.

use crate::copy::copy_verified;
use crate::library::{Library, META};
use crate::{Cancel, Error, Event, Reporter, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub copied: usize,
    pub up_to_date: usize,
    pub bytes: u64,
    pub failed: Vec<String>,
}

pub fn backup(lib: &Library, dest: &Path, report: &Reporter, cancel: &Cancel) -> Result<BackupResult> {
    let src = lib.root();
    let (s, d) = (canonical(src), canonical(dest));
    if d.starts_with(&s) || s.starts_with(&d) {
        return Err(Error::Other("The backup folder can't be inside the library (or the other way round).".into()));
    }
    std::fs::create_dir_all(dest)?;

    let db_dir = src.join(META);
    let mut todo: Vec<(PathBuf, PathBuf, u64)> = vec![];
    let mut result = BackupResult::default();
    for e in WalkDir::new(src).into_iter().filter_map(|e| e.ok()).filter(|e| e.file_type().is_file()) {
        let p = e.path();
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        if name.ends_with(".part") || (p.parent() == Some(&db_dir) && name.starts_with("library.db")) {
            continue;
        }
        let rel = p.strip_prefix(src).expect("walked from src");
        let target = dest.join(rel);
        let m = e.metadata().map_err(|e| Error::Other(e.to_string()))?;
        if same_file(&m, &target) {
            result.up_to_date += 1;
        } else {
            todo.push((p.to_path_buf(), target, m.len()));
        }
    }

    let total_bytes = todo.iter().map(|t| t.2).sum::<u64>().max(1);
    report(Event::Stage { name: "Backing up".into(), total: todo.len() });
    for (i, (from, to, len)) in todo.iter().enumerate() {
        cancel.check()?;
        let base = result.bytes;
        let label = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut n = 0u64;
        match copy_verified(from, to, cancel, |b| {
            n += b;
            report(Event::Progress {
                done: i,
                total: todo.len(),
                fraction: (base + n) as f64 / total_bytes as f64,
                label: label.clone(),
            })
        }) {
            Ok(_) => result.copied += 1,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => {
                report(Event::Warning { message: format!("{label}: {e}") });
                result.failed.push(label);
            }
        }
        result.bytes += len;
    }
    lib.snapshot_db(&dest.join(META).join("library.db"))?;
    Ok(result)
}

fn same_file(m: &std::fs::Metadata, target: &Path) -> bool {
    let Ok(t) = std::fs::metadata(target) else { return false };
    let secs = |m: &std::fs::Metadata| {
        m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs())
    };
    t.len() == m.len() && secs(&t) == secs(m)
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}
