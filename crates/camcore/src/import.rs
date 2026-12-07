//! Card → library, with every copy verified. Nothing on the card is changed.

use crate::copy::{copy_verified, unique_path};
use crate::formats::{self, SourceClip};
use crate::library::{day_dir, time_name, Known, Library, NewClip, ORIGINALS};
use crate::{Cancel, Error, Event, Reporter, Result};
use chrono::{Duration, NaiveDateTime};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct ImportOptions {
    /// Added to every camera time — for cameras whose clock was set wrong.
    pub clock_offset_minutes: i64,
}

/// What a card holds, compared with the library.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardSummary {
    pub total: usize,
    pub new_clips: usize,
    pub new_bytes: u64,
    pub first: Option<NaiveDateTime>,
    pub last: Option<NaiveDateTime>,
    /// Clips whose time came from the file date, not the camera.
    pub uncertain_times: usize,
    /// Clips on the card that were deleted from the library before; skipped.
    pub previously_deleted: usize,
    #[serde(skip)]
    pub clips_to_import: Vec<SourceClip>,
}

pub fn scan(lib: &Library, root: &Path, opts: &ImportOptions) -> Result<CardSummary> {
    let clips = formats::scan_all(root);
    let mut new = vec![];
    let mut previously_deleted = 0;
    for c in &clips {
        match lib.fingerprint_state(&c.fingerprint())? {
            Known::New => new.push(c.clone()),
            Known::Deleted => previously_deleted += 1,
            Known::InLibrary => {}
        }
    }
    let offset = Duration::minutes(opts.clock_offset_minutes);
    Ok(CardSummary {
        total: clips.len(),
        new_clips: new.len(),
        new_bytes: new.iter().map(|c| c.size).sum(),
        first: new.first().map(|c| c.recorded_at + offset),
        last: new.last().map(|c| c.recorded_at + offset),
        uncertain_times: new.iter().filter(|c| c.time_source == formats::TimeSource::File).count(),
        previously_deleted,
        clips_to_import: new,
    })
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported: Vec<i64>,
    pub failed: Vec<String>,
}

pub fn import(
    lib: &Library,
    clips: &[SourceClip],
    opts: &ImportOptions,
    report: &Reporter,
    cancel: &Cancel,
) -> Result<ImportResult> {
    let total_bytes: u64 = clips.iter().map(|c| c.size).sum::<u64>().max(1);
    let mut done_bytes = 0u64;
    let mut result = ImportResult::default();
    report(Event::Stage { name: "Copying from camera".into(), total: clips.len() });

    for (i, clip) in clips.iter().enumerate() {
        cancel.check()?;
        let when = clip.recorded_at + Duration::minutes(opts.clock_offset_minutes);
        let label = format!("Clip {} of {} · {}", i + 1, clips.len(), when.format("%b %-d, %-I:%M %p"));
        let base = done_bytes;
        let progress = |bytes: u64| {
            report(Event::Progress {
                done: i,
                total: clips.len(),
                fraction: (base + bytes) as f64 / total_bytes as f64,
                label: label.clone(),
            })
        };
        match import_one(lib, clip, when, cancel, progress) {
            Ok(id) => result.imported.push(id),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => {
                let name = clip.video.file_name().unwrap_or_default().to_string_lossy();
                report(Event::Warning { message: format!("{name}: {e}") });
                result.failed.push(name.into_owned());
            }
        }
        done_bytes += clip.size;
    }
    report(Event::Progress { done: clips.len(), total: clips.len(), fraction: 1.0, label: "Copied".into() });
    Ok(result)
}

fn import_one(
    lib: &Library,
    clip: &SourceClip,
    when: NaiveDateTime,
    cancel: &Cancel,
    progress: impl Fn(u64),
) -> Result<i64> {
    let source_name = clip.video.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let stem = clip.video.file_stem().unwrap_or_default().to_string_lossy();
    let ext = clip.video.extension().unwrap_or_default().to_string_lossy().to_uppercase();
    let dir = lib.abs(&format!("{ORIGINALS}/{}", day_dir(when)));
    let dest = unique_path(&dir.join(format!("{} {stem}.{ext}", time_name(when))));

    let mut copied = 0u64;
    let hash = copy_verified(&clip.video, &dest, cancel, |n| {
        copied += n;
        progress(copied)
    })?;

    let mut sidecars = vec![];
    for s in &clip.sidecars {
        let sext = s.extension().unwrap_or_default().to_string_lossy().to_uppercase();
        let sdest = dest.with_extension(sext);
        copy_verified(s, &sdest, cancel, |_| {})?;
        sidecars.push(lib.rel(&sdest));
    }

    lib.insert_clip(&NewClip {
        fingerprint: &clip.fingerprint(),
        hash: &hash,
        recorded_at: when,
        time_source: clip.time_source.as_str(),
        duration_ms: clip.duration_ms,
        format: clip.format,
        source_name: &source_name,
        original: &lib.rel(&dest),
        sidecars: &sidecars,
    })
}
