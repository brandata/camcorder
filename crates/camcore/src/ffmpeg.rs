//! Finding and running ffmpeg / ffprobe.
//!
//! The installed app ships both binaries next to its executable (Tauri
//! "sidecars"); during development the system copies on PATH are used.

use crate::{Cancel, Error, Result};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

impl Tools {
    pub fn locate() -> Result<Self> {
        Ok(Self {
            ffmpeg: find("ffmpeg", "CAMCORE_FFMPEG").ok_or(Error::FfmpegMissing)?,
            ffprobe: find("ffprobe", "CAMCORE_FFPROBE").ok_or(Error::FfmpegMissing)?,
        })
    }

    pub fn probe(&self, path: &Path) -> Result<MediaInfo> {
        let out = command(&self.ffprobe)
            .args(["-v", "error", "-of", "json", "-show_format", "-show_streams"])
            .arg(path)
            .output()?;
        if !out.status.success() {
            return Err(Error::Ffmpeg {
                file: path.into(),
                detail: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            });
        }
        let v: serde_json::Value =
            serde_json::from_slice(&out.stdout).map_err(|e| Error::Other(e.to_string()))?;
        Ok(MediaInfo::from_ffprobe(&v))
    }

    /// Run ffmpeg with `args`, reporting progress as a 0–1 fraction of `duration` seconds.
    pub fn run(
        &self,
        args: &[OsString],
        cwd: Option<&Path>,
        duration: f64,
        file: &Path,
        cancel: &Cancel,
        mut on_fraction: impl FnMut(f64),
    ) -> Result<()> {
        let mut cmd = command(&self.ffmpeg);
        cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-progress", "pipe:1", "-nostats"])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        let mut child = cmd.spawn()?;
        let mut stderr = child.stderr.take().expect("piped");
        let err_thread = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = stderr.read_to_string(&mut s);
            s
        });
        let stdout = child.stdout.take().expect("piped");
        for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
            if cancel.is_cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Cancelled);
            }
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
                if duration > 0.0 {
                    on_fraction((us / 1e6 / duration).clamp(0.0, 1.0));
                }
            }
        }
        let status = child.wait()?;
        let stderr = err_thread.join().unwrap_or_default();
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if !status.success() {
            let tail: Vec<&str> = stderr.lines().rev().take(6).collect();
            return Err(Error::Ffmpeg {
                file: file.into(),
                detail: tail.into_iter().rev().collect::<Vec<_>>().join("\n"),
            });
        }
        on_fraction(1.0);
        Ok(())
    }

    /// Save one frame of `video` as a small JPEG.
    pub fn thumbnail(&self, video: &Path, out: &Path, at_seconds: f64) -> Result<()> {
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        let status = command(&self.ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-ss"])
            .arg(format!("{at_seconds:.2}"))
            .arg("-i")
            .arg(video)
            .args(["-frames:v", "1", "-vf", "scale=320:-2", "-q:v", "4"])
            .arg(out)
            .status()?;
        if status.success() && out.is_file() {
            Ok(())
        } else {
            Err(Error::Ffmpeg { file: video.into(), detail: "could not make thumbnail".into() })
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MediaInfo {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    /// Display aspect ratio (width / height as shown), e.g. 1.333 for 4:3.
    pub display_aspect: f64,
    pub interlaced: bool,
    pub has_audio: bool,
}

impl MediaInfo {
    fn from_ffprobe(v: &serde_json::Value) -> Self {
        let mut info = MediaInfo {
            duration: v["format"]["duration"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0),
            ..Default::default()
        };
        for s in v["streams"].as_array().into_iter().flatten() {
            match s["codec_type"].as_str() {
                Some("video") if info.width == 0 => {
                    info.width = s["width"].as_u64().unwrap_or(0) as u32;
                    info.height = s["height"].as_u64().unwrap_or(0) as u32;
                    info.interlaced =
                        matches!(s["field_order"].as_str(), Some("tt" | "bb" | "tb" | "bt"));
                    info.display_aspect = ratio(s["display_aspect_ratio"].as_str())
                        .or_else(|| {
                            ratio(s["sample_aspect_ratio"].as_str())
                                .map(|sar| sar * info.width as f64 / info.height.max(1) as f64)
                        })
                        .unwrap_or(info.width as f64 / info.height.max(1) as f64);
                }
                Some("audio") => info.has_audio = true,
                _ => {}
            }
        }
        info
    }

    /// Square-pixel output size that keeps the picture's shape (even numbers for H.264).
    pub fn output_size(&self) -> (u32, u32) {
        let h = self.height.max(2) & !1;
        let w = ((h as f64 * self.display_aspect).round() as u32 + 1) & !1;
        (w, h)
    }
}

fn ratio(s: Option<&str>) -> Option<f64> {
    let (a, b) = s?.split_once(':')?;
    let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
    (a > 0.0 && b > 0.0).then(|| a / b)
}

fn exe_name(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

fn find(name: &str, env: &str) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(env).map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let file = exe_name(name);
    if let Some(p) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join(&file)))
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    std::env::var_os("PATH")
        .and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(&file)).find(|p| p.is_file()))
}

/// A Command that never flashes a console window on Windows.
pub(crate) fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntsc_4_3_becomes_640x480() {
        let i = MediaInfo { width: 704, height: 480, display_aspect: 4.0 / 3.0, ..Default::default() };
        assert_eq!(i.output_size(), (640, 480));
    }

    #[test]
    fn hd_anamorphic_becomes_1920x1080() {
        let i = MediaInfo { width: 1440, height: 1080, display_aspect: 16.0 / 9.0, ..Default::default() };
        assert_eq!(i.output_size(), (1920, 1080));
    }
}
