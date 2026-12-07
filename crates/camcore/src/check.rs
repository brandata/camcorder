//! Check the library: re-read every original and compare it with the
//! fingerprint (BLAKE3 hash) taken when it was imported. Catches files that
//! went missing or were silently damaged (failing disk, bad copy, bit rot).
//!
//! Repairs only with proof: a damaged original is replaced from the backup if,
//! and only if, the backup's copy matches the import fingerprint. The backup is
//! checked the same way and repaired from a library copy that checked out.

use crate::copy::{copy_verified, hash_file_progress};
use crate::library::{Clip, Library, META};
use crate::{Cancel, Error, Event, Reporter, Result};
use chrono::{Local, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::path::Path;

const LAST_CHECK: &str = "last-check.json";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub clips: usize,
    pub ok: usize,
    /// Originals replaced with a good copy from the backup.
    pub repaired: Vec<String>,
    /// Originals missing or damaged with no good copy to repair from.
    pub damaged: Vec<String>,
    /// Stamped videos that were gone; "Add stamps" makes them again.
    pub videos_missing: usize,
    /// Backup copies checked (None: no backup folder available).
    pub backup_checked: Option<usize>,
    pub backup_repaired: Vec<String>,
    pub backup_damaged: Vec<String>,
}

impl CheckResult {
    pub fn problems(&self) -> usize {
        self.damaged.len() + self.backup_damaged.len()
    }
}

/// Kept in the library so the app can say "last checked 3 weeks ago".
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckRecord {
    pub at: NaiveDateTime,
    pub clips: usize,
    pub problems: usize,
    pub repaired: usize,
}

pub fn last_check(lib: &Library) -> Option<CheckRecord> {
    serde_json::from_slice(&std::fs::read(lib.root().join(META).join(LAST_CHECK)).ok()?).ok()
}

pub fn check(lib: &Library, backup: Option<&Path>, report: &Reporter, cancel: &Cancel) -> Result<CheckResult> {
    let clips = lib.clips()?;
    let backup = backup.filter(|b| b.is_dir());
    let mut r = CheckResult { clips: clips.len(), ..Default::default() };

    // ---- the library ----
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let total = clips.iter().map(|c| size(&lib.abs(&c.original))).sum::<u64>().max(1);
    let mut done_bytes = 0u64;
    let mut good = vec![false; clips.len()];
    report(Event::Stage { name: "Checking your videos".into(), total: clips.len() });
    for (i, clip) in clips.iter().enumerate() {
        let path = lib.abs(&clip.original);
        let mut progress = |b: u64| {
            done_bytes += b;
            report(Event::Progress {
                done: i,
                total: clips.len(),
                fraction: done_bytes as f64 / total as f64,
                label: format!("{} of {} checked", i, clips.len()),
            })
        };
        let state = verify(&path, &clip.hash, cancel, &mut progress)?;
        if state == State::Good {
            good[i] = true;
            r.ok += 1;
        } else if let Some(b) = backup.map(|b| b.join(&clip.original)).filter(|b| b.is_file())
            && verify(&b, &clip.hash, cancel, |_| {})? == State::Good
        {
            copy_verified(&b, &path, cancel, |_| {})?;
            good[i] = true;
            r.repaired.push(name(clip));
            report(Event::Warning { message: format!("{}: was {}; replaced with the good copy from the backup.", name(clip), state.word()) });
        } else {
            r.damaged.push(name(clip));
            report(Event::Warning { message: format!("{}: {} and no good copy to repair it from.", name(clip), state.word()) });
        }

        // Date files aren't needed after import, but put them back if we can.
        for s in &clip.sidecars {
            let (p, b) = (lib.abs(s), backup.map(|b| b.join(s)));
            if !p.exists() && let Some(b) = b.filter(|b| b.is_file()) {
                let _ = copy_verified(&b, &p, cancel, |_| {});
            }
        }
        if let Some(v) = &clip.video && !lib.abs(v).is_file() {
            lib.clear_video(clip.id)?;
            r.videos_missing += 1;
        }
    }

    // ---- the backup ----
    if let Some(bak) = backup {
        let in_backup: Vec<(usize, &Clip)> =
            clips.iter().enumerate().filter(|(_, c)| bak.join(&c.original).is_file()).collect();
        let total = in_backup.iter().map(|(_, c)| size(&bak.join(&c.original))).sum::<u64>().max(1);
        let mut done_bytes = 0u64;
        report(Event::Stage { name: "Checking the backup".into(), total: in_backup.len() });
        for (n, (i, clip)) in in_backup.iter().enumerate() {
            let path = bak.join(&clip.original);
            let state = verify(&path, &clip.hash, cancel, |b| {
                done_bytes += b;
                report(Event::Progress {
                    done: n,
                    total: in_backup.len(),
                    fraction: done_bytes as f64 / total as f64,
                    label: format!("{} of {} checked", n, in_backup.len()),
                })
            })?;
            if state == State::Good {
                continue;
            }
            if good[*i] {
                copy_verified(&lib.abs(&clip.original), &path, cancel, |_| {})?;
                r.backup_repaired.push(name(clip));
                report(Event::Warning { message: format!("Backup copy of {}: was {}; replaced from your library.", name(clip), state.word()) });
            } else {
                r.backup_damaged.push(name(clip));
                report(Event::Warning { message: format!("Backup copy of {}: {} too.", name(clip), state.word()) });
            }
        }
        r.backup_checked = Some(in_backup.len());
    }

    let record = CheckRecord {
        at: Local::now().naive_local(),
        clips: r.clips,
        problems: r.problems(),
        repaired: r.repaired.len() + r.backup_repaired.len(),
    };
    std::fs::write(lib.root().join(META).join(LAST_CHECK), serde_json::to_vec_pretty(&record).unwrap_or_default())?;
    Ok(r)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Good,
    Missing,
    Damaged,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Good => "fine",
            State::Missing => "missing",
            State::Damaged => "damaged",
        }
    }
}

fn verify(path: &Path, hash: &str, cancel: &Cancel, on_bytes: impl FnMut(u64)) -> Result<State> {
    if !path.is_file() {
        return Ok(State::Missing);
    }
    match hash_file_progress(path, cancel, on_bytes) {
        Ok(h) if h.to_hex().as_str() == hash => Ok(State::Good),
        Ok(_) => Ok(State::Damaged),
        Err(Error::Cancelled) => Err(Error::Cancelled),
        // Unreadable (I/O error from a failing disk) counts as damaged.
        Err(_) => Ok(State::Damaged),
    }
}

fn name(c: &Clip) -> String {
    format!("{} ({})", c.source_name, c.recorded_at.format("%Y-%m-%d %H:%M"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::NewClip;

    fn add(lib: &Library, n: u8) -> String {
        let rel = format!("Originals/{n}.MOD");
        let data = vec![n; 1000];
        std::fs::create_dir_all(lib.abs("Originals")).unwrap();
        std::fs::write(lib.abs(&rel), &data).unwrap();
        let hash = blake3::hash(&data).to_hex().to_string();
        let t = chrono::NaiveDate::from_ymd_opt(2026, 4, 11).unwrap().and_hms_opt(11, 0, n as u32).unwrap();
        lib.insert_clip(&NewClip {
            fingerprint: &rel, hash: &hash, recorded_at: t, time_source: "camera", duration_ms: None,
            format: "mod", source_name: &rel, original: &rel, sidecars: &[],
        })
        .unwrap();
        rel
    }

    #[test]
    fn finds_and_repairs_damage_both_ways() {
        let dir = tempfile::tempdir().unwrap();
        let (lib_dir, bak) = (dir.path().join("lib"), dir.path().join("bak"));
        let lib = Library::open(&lib_dir).unwrap();
        let (a, b, c) = (add(&lib, 1), add(&lib, 2), add(&lib, 3));
        std::fs::create_dir(&bak).unwrap();
        crate::backup::backup(&lib, &bak, &|_| {}, &Cancel::new()).unwrap();

        let r = check(&lib, Some(&bak), &|_| {}, &Cancel::new()).unwrap();
        assert_eq!((r.ok, r.problems(), r.backup_checked), (3, 0, Some(3)));

        // a: damaged in the library → repaired from backup.
        // b: damaged in the backup → repaired from the library.
        // c: damaged in both → reported, left alone.
        std::fs::write(lib.abs(&a), b"rot").unwrap();
        std::fs::write(bak.join(&b), b"rot").unwrap();
        std::fs::write(lib.abs(&c), b"rot").unwrap();
        std::fs::write(bak.join(&c), b"rot").unwrap();
        let r = check(&lib, Some(&bak), &|_| {}, &Cancel::new()).unwrap();
        assert_eq!((r.ok, r.repaired.len(), r.damaged.len()), (1, 1, 1));
        assert_eq!((r.backup_repaired.len(), r.backup_damaged.len()), (1, 1));
        assert_eq!(std::fs::read(lib.abs(&a)).unwrap(), vec![1u8; 1000]);
        assert_eq!(std::fs::read(bak.join(&b)).unwrap(), vec![2u8; 1000]);
        assert_eq!(std::fs::read(lib.abs(&c)).unwrap(), b"rot");

        // Missing with no backup at all.
        std::fs::remove_file(lib.abs(&b)).unwrap();
        let r = check(&lib, None, &|_| {}, &Cancel::new()).unwrap();
        assert_eq!((r.damaged.len(), r.backup_checked), (2, None));
        assert_eq!(last_check(&lib).unwrap().problems, 2);
    }
}
