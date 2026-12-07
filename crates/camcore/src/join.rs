//! Join clips (a day, a named group, any selection) into one video.

use crate::ffmpeg::Tools;
use crate::library::{Library, JOINED};
use crate::{Cancel, Error, Event, Reporter, Result};
use std::ffi::OsString;
use std::path::PathBuf;

pub fn join(
    lib: &Library,
    tools: &Tools,
    clip_ids: &[i64],
    name: &str,
    report: &Reporter,
    cancel: &Cancel,
) -> Result<PathBuf> {
    let clips = lib.clips_by_ids(clip_ids)?; // ordered by recording time
    let videos: Vec<PathBuf> = clips.iter().filter_map(|c| c.video.as_deref()).map(|v| lib.abs(v)).collect();
    if videos.is_empty() {
        return Err(Error::Other("None of these clips have been converted yet.".into()));
    }
    report(Event::Stage { name: format!("Joining {} clips", videos.len()), total: videos.len() });

    let mut sizes = vec![];
    let mut duration = 0.0;
    for v in &videos {
        let i = tools.probe(v)?;
        duration += i.duration;
        sizes.push((i.width, i.height));
    }
    let same_shape = sizes.windows(2).all(|w| w[0] == w[1]);

    let work = tempfile::Builder::new().prefix("camcore-join-").tempdir()?;
    let list = work.path().join("list.txt");
    let body: String = videos
        .iter()
        .map(|v| format!("file '{}'\n", v.to_string_lossy().replace('\'', "'\\''")))
        .collect();
    std::fs::write(&list, body)?;

    let dir = lib.abs(JOINED);
    std::fs::create_dir_all(&dir)?;
    let out = crate::copy::unique_path(&dir.join(format!("{}.mp4", safe_name(name))));
    let tmp = crate::copy::part_path(&out);

    let mut args: Vec<OsString> =
        ["-y", "-f", "concat", "-safe", "0", "-i"].map(OsString::from).to_vec();
    args.push(list.into());
    if same_shape {
        // All our videos share one encoding, so they join instantly without re-encoding.
        args.extend(["-c", "copy"].map(OsString::from));
    } else {
        let (w, h) = sizes[0];
        args.extend(
            [
                "-vf",
                &format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1"),
                "-c:v", "libx264", "-crf", "18", "-preset", "medium", "-c:a", "aac", "-b:a", "192k",
            ]
            .map(OsString::from),
        );
    }
    args.extend(["-movflags", "+faststart", "-f", "mp4"].map(OsString::from));
    args.push(tmp.clone().into());

    let total = videos.len();
    let r = tools.run(&args, None, duration, &out, cancel, |f| {
        report(Event::Progress { done: (f * total as f64) as usize, total, fraction: f, label: name.to_string() })
    });
    if let Err(e) = r {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, &out)?;
    lib.add_export(name, &lib.rel(&out), videos.len())?;
    Ok(out)
}

/// File-name-safe on Windows, macOS and Linux.
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '-' } else { c })
        .collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() { "Joined video".into() } else { s }
}

#[cfg(test)]
mod tests {
    #[test]
    fn safe_names() {
        assert_eq!(super::safe_name("Trip: Banff/2009"), "Trip- Banff-2009");
        assert_eq!(super::safe_name(" .. "), "Joined video");
    }
}
