//! Mirror the library to a backup folder. Adds and updates; never deletes.
//!
//! The backup is a plain copy of the library folder, so it can be opened as a
//! library itself (or copied back) without this app.

use crate::copy::{copy_verified, hash_file};
use crate::library::{Library, META};
use crate::{Cancel, Error, Event, Reporter, Result};
use chrono::{Local, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Written into the library's `.camcorder` folder after each backup.
const LAST_BACKUP: &str = "last-backup.json";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub copied: usize,
    pub up_to_date: usize,
    pub bytes: u64,
    pub failed: Vec<String>,
}

/// What the UI needs to nudge: is the drive here, and how far behind is it?
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatus {
    /// The backup folder exists right now (its drive is plugged in).
    pub available: bool,
    /// Backup and library are on the same drive: no protection if it fails.
    pub same_drive: bool,
    /// Clips whose original isn't in the backup yet.
    pub pending_clips: usize,
    /// Every file (originals, stamped videos, joined videos…) to copy.
    pub pending_files: usize,
    pub pending_bytes: u64,
    /// Last finished backup to this folder.
    pub last_backup: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    at: NaiveDateTime,
    dest: PathBuf,
}

struct Todo {
    from: PathBuf,
    to: PathBuf,
    rel: String,
    len: u64,
}

struct Plan {
    todo: Vec<Todo>,
    up_to_date: usize,
}

fn plan(lib: &Library, dest: &Path) -> Result<Plan> {
    let src = lib.root();
    let (s, d) = (canonical(src), canonical(dest));
    if d.starts_with(&s) || s.starts_with(&d) {
        return Err(Error::Other("The backup folder can't be inside the library (or the other way round).".into()));
    }
    let db_dir = src.join(META);
    let mut plan = Plan { todo: vec![], up_to_date: 0 };
    for e in WalkDir::new(src).into_iter().filter_map(|e| e.ok()).filter(|e| e.file_type().is_file()) {
        let p = e.path();
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        if name.ends_with(".part")
            || (p.parent() == Some(&db_dir) && (name.starts_with("library.db") || name.ends_with(".json")))
        {
            continue;
        }
        let target = dest.join(p.strip_prefix(src).expect("walked from src"));
        let m = e.metadata().map_err(|e| Error::Other(e.to_string()))?;
        if same_file(&m, &target) {
            plan.up_to_date += 1;
        } else {
            plan.todo.push(Todo { from: p.to_path_buf(), to: target, rel: lib.rel(p), len: m.len() });
        }
    }
    Ok(plan)
}

/// Cheap enough to poll every few seconds (it only compares sizes and dates).
pub fn status(lib: &Library, dest: &Path) -> Result<BackupStatus> {
    let last_backup = read_record(lib).filter(|r| canonical(&r.dest) == canonical(dest)).map(|r| r.at);
    if !dest.is_dir() {
        return Ok(BackupStatus { last_backup, ..Default::default() });
    }
    let plan = plan(lib, dest)?;
    let originals: HashSet<String> = lib.clips()?.into_iter().map(|c| c.original).collect();
    Ok(BackupStatus {
        available: true,
        same_drive: same_drive(lib.root(), dest),
        pending_clips: plan.todo.iter().filter(|t| originals.contains(&t.rel)).count(),
        pending_files: plan.todo.len(),
        pending_bytes: plan.todo.iter().map(|t| t.len).sum(),
        last_backup,
    })
}

pub fn backup(lib: &Library, dest: &Path, report: &Reporter, cancel: &Cancel) -> Result<BackupResult> {
    // Never create the folder: if it's missing, its drive is probably unplugged,
    // and creating it would quietly fill the computer's own disk instead.
    if !dest.is_dir() {
        return Err(Error::Other(format!(
            "The backup folder “{}” isn’t there. If it’s on an external drive, plug the drive in and try again.",
            dest.display()
        )));
    }
    let plan = plan(lib, dest)?;
    let hashes: HashMap<String, String> = lib.clips()?.into_iter().map(|c| (c.original, c.hash)).collect();
    let mut result = BackupResult { up_to_date: plan.up_to_date, ..Default::default() };
    let todo = plan.todo;
    let total_bytes = todo.iter().map(|t| t.len).sum::<u64>().max(1);
    report(Event::Stage { name: "Backing up".into(), total: todo.len() });
    for (i, t) in todo.iter().enumerate() {
        cancel.check()?;
        let base = result.bytes;
        let label = t.from.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Replacing an original already in the backup? Only with one that still
        // matches its import fingerprint, so damage never spreads to the backup.
        if let Some(h) = hashes.get(&t.rel)
            && t.to.exists()
            && hash_file(&t.from).ok().map(|x| x.to_hex().to_string()).as_ref() != Some(h)
        {
            report(Event::Warning {
                message: format!("{label}: not backed up, because it no longer matches the original import. Run “Check library”."),
            });
            result.failed.push(label);
            result.bytes += t.len;
            continue;
        }
        let mut n = 0u64;
        match copy_verified(&t.from, &t.to, cancel, |b| {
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
        result.bytes += t.len;
    }
    lib.snapshot_db(&dest.join(META).join("library.db"))?;
    if result.failed.is_empty() {
        let r = Record { at: Local::now().naive_local(), dest: dest.to_path_buf() };
        std::fs::write(lib.root().join(META).join(LAST_BACKUP), serde_json::to_vec_pretty(&r).unwrap_or_default())?;
    }
    Ok(result)
}

fn read_record(lib: &Library) -> Option<Record> {
    serde_json::from_slice(&std::fs::read(lib.root().join(META).join(LAST_BACKUP)).ok()?).ok()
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

#[cfg(unix)]
fn same_drive(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_drive(a: &Path, b: &Path) -> bool {
    // Windows: compare drive letters / volume prefixes.
    let prefix = |p: &Path| canonical(p).components().next().map(|c| c.as_os_str().to_ascii_lowercase());
    prefix(a).is_some() && prefix(a) == prefix(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::NewClip;

    #[test]
    fn status_tracks_pending_and_refuses_missing_drive() {
        let dir = tempfile::tempdir().unwrap();
        let (lib_dir, dest) = (dir.path().join("lib"), dir.path().join("bak"));
        let lib = Library::open(&lib_dir).unwrap();
        std::fs::create_dir_all(lib_dir.join("Originals")).unwrap();
        std::fs::write(lib_dir.join("Originals/a.MOD"), b"video").unwrap();
        let t = chrono::NaiveDate::from_ymd_opt(2026, 4, 11).unwrap().and_hms_opt(11, 0, 0).unwrap();
        lib.insert_clip(&NewClip {
            fingerprint: "fp", hash: blake3::hash(b"video").to_hex().as_str(), recorded_at: t, time_source: "camera", duration_ms: None,
            format: "mod", source_name: "a.MOD", original: "Originals/a.MOD", sidecars: &[],
        })
        .unwrap();

        let s = status(&lib, &dest).unwrap();
        assert!(!s.available);
        assert!(backup(&lib, &dest, &|_| {}, &Cancel::new()).is_err());
        assert!(!dest.exists(), "a missing backup folder must not be created");

        std::fs::create_dir(&dest).unwrap();
        let s = status(&lib, &dest).unwrap();
        assert!(s.available && s.same_drive);
        assert_eq!((s.pending_clips, s.pending_files, s.last_backup), (1, 1, None));

        backup(&lib, &dest, &|_| {}, &Cancel::new()).unwrap();
        let s = status(&lib, &dest).unwrap();
        assert_eq!((s.pending_clips, s.pending_files), (0, 0));
        assert!(s.last_backup.is_some());

        // A damaged original must not overwrite its good backup copy.
        std::fs::write(lib_dir.join("Originals/a.MOD"), b"rotten").unwrap();
        let r = backup(&lib, &dest, &|_| {}, &Cancel::new()).unwrap();
        assert_eq!(r.failed.len(), 1);
        assert_eq!(std::fs::read(dest.join("Originals/a.MOD")).unwrap(), b"video");
    }
}
