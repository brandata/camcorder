//! Original clip → stamped, deinterlaced H.264 MP4 that plays everywhere.

use crate::ffmpeg::{MediaInfo, Tools};
use crate::library::{day_dir, time_name, Clip, Library, META, VIDEOS};
use crate::stamp::{self, StampStyle};
use crate::{Cancel, Error, Event, Reporter, Result};
use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use serde::Serialize;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc, Mutex,
};

#[derive(Debug, Clone)]
pub struct ConvertSettings {
    /// x264 quality: lower is better and bigger. 18 is visually lossless for SD.
    pub crf: u8,
    pub preset: String,
    pub workers: usize,
}

impl Default for ConvertSettings {
    fn default() -> Self {
        Self {
            crf: 18,
            preset: "medium".into(),
            workers: (std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2) / 2).clamp(1, 4),
        }
    }
}

/// Build the ffmpeg arguments for one clip. Pure: easy to test and to read.
pub fn build_args(
    input: &Path,
    output: &Path,
    info: &MediaInfo,
    style: &StampStyle,
    recorded_at: NaiveDateTime,
    settings: &ConvertSettings,
) -> (Vec<OsString>, Vec<(String, String)>) {
    let (w, h) = info.output_size();
    let mut chain = vec![];
    if info.interlaced {
        // One output frame per field: keeps the smooth 60-fields-a-second motion of tape.
        chain.push("bwdif=mode=send_field:parity=auto:deint=all".to_string());
    }
    chain.push(format!("scale={w}:{h}:flags=lanczos"));
    chain.push("setsar=1".into());
    let stamp = stamp::render(style, recorded_at, h);
    chain.extend(stamp.filters);
    chain.push("format=yuv420p".into());
    let graph = format!("[0:v]{}[v]", chain.join(","));

    let mut a: Vec<OsString> = vec!["-y".into(), "-i".into(), input.into()];
    if !info.has_audio {
        // Silent track so every output has audio and joins cleanly.
        a.extend(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"].map(OsString::from));
    }
    a.extend(["-filter_complex".into(), graph.into(), "-map".into(), "[v]".into()]);
    a.extend(["-map", if info.has_audio { "0:a:0" } else { "1:a" }].map(OsString::from));
    if !info.has_audio {
        a.push("-shortest".into());
    }
    let created = Local
        .from_local_datetime(&recorded_at)
        .earliest()
        .map(|t| t.with_timezone(&Utc).format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
        .unwrap_or_default();
    a.extend(
        [
            "-c:v", "libx264", "-preset", &settings.preset, "-crf", &settings.crf.to_string(),
            "-profile:v", "high", "-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-ac", "2",
            "-movflags", "+faststart", "-metadata", &format!("creation_time={created}"), "-f", "mp4",
        ]
        .map(OsString::from),
    );
    a.push(output.into());
    (a, stamp.files)
}

/// Convert one file. `fonts` is the folder holding the stamp fonts.
pub fn convert_file(
    tools: &Tools,
    fonts: &Path,
    input: &Path,
    output: &Path,
    recorded_at: NaiveDateTime,
    style: &StampStyle,
    settings: &ConvertSettings,
    cancel: &Cancel,
    on_fraction: impl FnMut(f64),
) -> Result<MediaInfo> {
    let info = probe_clip(tools, input)?;
    if info.width == 0 {
        return Err(Error::Other(format!("{} has no video", input.display())));
    }
    if let Some(p) = output.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = crate::copy::part_path(output);
    let work = prepare_workdir(fonts, style)?;
    let (args, files) = build_args(input, &tmp, &info, style, recorded_at, settings);
    for (name, text) in files {
        std::fs::write(work.path().join(name), text)?;
    }
    let duration = info.duration;
    if let Err(e) = tools.run(&args, Some(work.path()), duration, input, cancel, on_fraction) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, output)?;
    if let Some(t) = Local.from_local_datetime(&recorded_at).earliest() {
        crate::copy::set_modified(output, t.into());
    }
    Ok(info)
}

/// Probe a camera file, trusting its `.MOI` sidecar over the stream for the
/// picture's shape (16:9 clips are often flagged 4:3 in the stream).
pub fn probe_clip(tools: &Tools, input: &Path) -> Result<MediaInfo> {
    let mut info = tools.probe(input)?;
    if let Some(aspect) = crate::formats::moi::sidecar_aspect(input) {
        info.display_aspect = aspect;
    }
    Ok(info)
}

/// Render a single frame with `style` — for the style picker preview.
pub fn preview_frame(
    tools: &Tools,
    fonts: &Path,
    input: &Path,
    recorded_at: NaiveDateTime,
    style: &StampStyle,
    out_jpg: &Path,
) -> Result<()> {
    let info = probe_clip(tools, input)?;
    let work = prepare_workdir(fonts, style)?;
    let (w, h) = info.output_size();
    let mut chain = vec![];
    if info.interlaced {
        chain.push("bwdif=mode=send_frame:parity=auto:deint=all".to_string());
    }
    chain.push(format!("scale={w}:{h}:flags=lanczos,setsar=1"));
    let stamp = stamp::render(style, recorded_at, h);
    chain.extend(stamp.filters);
    for (name, text) in stamp.files {
        std::fs::write(work.path().join(name), text)?;
    }
    let seek = (info.duration / 3.0).min(1.5);
    let args: Vec<OsString> = vec![
        "-y".into(), "-ss".into(), format!("{seek:.2}").into(), "-i".into(), input.into(),
        "-frames:v".into(), "1".into(), "-vf".into(), chain.join(",").into(), "-q:v".into(), "3".into(),
        out_jpg.into(),
    ];
    if let Some(p) = out_jpg.parent() {
        std::fs::create_dir_all(p)?;
    }
    tools.run(&args, Some(work.path()), 0.0, input, &Cancel::new(), |_| {})
}

fn prepare_workdir(fonts: &Path, style: &StampStyle) -> Result<tempfile::TempDir> {
    let work = tempfile::Builder::new().prefix("camcore-").tempdir()?;
    if !style.font.is_empty() {
        std::fs::copy(fonts.join(&style.font), work.path().join(&style.font))
            .map_err(|e| Error::Other(format!("stamp font {}: {e}", style.font)))?;
    }
    Ok(work)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertResult {
    pub converted: usize,
    pub failed: Vec<String>,
}

/// Convert many clips in parallel and record the results in the library.
pub fn convert_clips(
    lib: &Library,
    tools: &Tools,
    fonts: &Path,
    clips: Vec<Clip>,
    style: &StampStyle,
    settings: &ConvertSettings,
    report: &Reporter,
    cancel: &Cancel,
) -> Result<ConvertResult> {
    let total = clips.len();
    report(Event::Stage { name: "Adding date stamps".into(), total });
    if total == 0 {
        return Ok(ConvertResult::default());
    }
    // Plan output paths up front, on this thread, so workers never race on names.
    let mut jobs = VecDeque::new();
    let mut planned: Vec<PathBuf> = vec![];
    for (idx, c) in clips.into_iter().enumerate() {
        let out = match &c.video {
            Some(v) => lib.abs(v),
            None => {
                let dir = lib.abs(&format!("{VIDEOS}/{}", day_dir(c.recorded_at)));
                let mut p = dir.join(format!("{}.mp4", time_name(c.recorded_at)));
                let mut n = 2;
                while p.exists() || planned.contains(&p) {
                    p = dir.join(format!("{} {n}.mp4", time_name(c.recorded_at)));
                    n += 1;
                }
                p
            }
        };
        planned.push(out.clone());
        let input = lib.abs(&c.original);
        jobs.push_back((idx, c, input, out));
    }

    let queue = Mutex::new(jobs);
    let fractions = Mutex::new(vec![0.0f64; total]);
    // Several clips run at once, so progress names no single clip: just how many are done.
    let finished_count = AtomicUsize::new(0);
    let status = |n: usize| format!("{n} of {total} done");
    let (tx, rx) = mpsc::channel::<(Clip, PathBuf, Result<MediaInfo>)>();
    let workers = settings.workers.clamp(1, total);
    let mut result = ConvertResult::default();
    let mut finished = 0usize;

    std::thread::scope(|s| {
        for _ in 0..workers {
            let tx = tx.clone();
            let (queue, fractions, finished_count, status) = (&queue, &fractions, &finished_count, &status);
            s.spawn(move || loop {
                let Some((idx, clip, input, out)) = queue.lock().unwrap().pop_front() else { break };
                if cancel.is_cancelled() {
                    break;
                }
                let r = convert_file(tools, fonts, &input, &out, clip.recorded_at, style, settings, cancel, |f| {
                    let mut fr = fractions.lock().unwrap();
                    fr[idx] = f;
                    let overall = fr.iter().sum::<f64>() / total as f64;
                    drop(fr);
                    let n = finished_count.load(Ordering::Relaxed);
                    report(Event::Progress { done: n, total, fraction: overall, label: status(n) });
                });
                fractions.lock().unwrap()[idx] = 1.0;
                if tx.send((clip, out, r)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        for (clip, out, r) in rx {
            finished += 1;
            finished_count.store(finished, Ordering::Relaxed);
            match r {
                Ok(info) => {
                    let thumb_rel = format!("{META}/thumbs/{}.jpg", clip.id);
                    let thumb = tools
                        .thumbnail(&out, &lib.abs(&thumb_rel), (info.duration / 3.0).min(1.5))
                        .ok()
                        .map(|_| thumb_rel);
                    if let Err(e) = lib.set_video(clip.id, &lib.rel(&out), thumb.as_deref(), &style.key) {
                        report(Event::Warning { message: format!("saving {}: {e}", clip.source_name) });
                    }
                    result.converted += 1;
                }
                Err(Error::Cancelled) => {}
                Err(e) => {
                    report(Event::Warning { message: format!("{}: {e}", clip.source_name) });
                    result.failed.push(clip.source_name.clone());
                }
            }
            let overall = fractions.lock().unwrap().iter().sum::<f64>() / total as f64;
            report(Event::Progress { done: finished, total, fraction: overall, label: status(finished) });
        }
    });
    cancel.check()?;
    Ok(result)
}
