//! Vintage date/time stamps.
//!
//! A style is plain data. To add a look, add a preset here (or, later, load
//! one from a JSON file) — the converter never needs to change.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StampStyle {
    pub id: String,
    /// `id` plus a fingerprint of everything else: changes whenever the look
    /// changes, so videos made with an older version can be offered a re-stamp.
    #[serde(default)]
    pub key: String,
    pub name: String,
    pub description: String,
    /// File name inside the app's fonts folder.
    pub font: String,
    /// Lines from top to bottom.
    pub lines: Vec<StampLine>,
    /// ffmpeg colour, e.g. `white` or `#ff7a1a`.
    pub color: String,
    /// Text height as a fraction of picture height.
    pub size: f64,
    pub corner: Corner,
    pub shadow: bool,
    /// Optional soft halo colour (with alpha), e.g. `#ff5a00@0.35`.
    pub glow: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StampLine {
    /// Fixed date text (chrono format), e.g. `APR. 11 2026`.
    Date { format: String, uppercase: bool },
    /// Running clock that ticks with the video (strftime format).
    Clock { format: String },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    BottomRight,
    BottomLeft,
}

pub const DEFAULT_STYLE: &str = "camcorder";

/// Bump when converted videos change for every style (e.g. their shape), so
/// existing videos are offered a re-stamp. 2: 16:9 from the MOI sidecar.
const CONVERT_VERSION: u32 = 2;

pub fn presets() -> Vec<StampStyle> {
    let mut all = builtin();
    for s in &mut all {
        s.key = s.compute_key();
    }
    all
}

impl StampStyle {
    fn compute_key(&self) -> String {
        let mut bare = self.clone();
        bare.key.clear();
        let mut hasher = blake3::Hasher::new();
        hasher.update(&serde_json::to_vec(&bare).unwrap_or_default());
        hasher.update(&CONVERT_VERSION.to_le_bytes());
        let hash = hasher.finalize();
        format!("{}-{}", self.id, &hash.to_hex()[..8])
    }
}

fn builtin() -> Vec<StampStyle> {
    let vt323 = "VT323-Regular.ttf".to_string();
    vec![
        StampStyle {
            id: "camcorder".into(),
            key: String::new(),
            name: "Camcorder".into(),
            description: "White blocky text with a ticking clock, like a 90s camcorder.".into(),
            font: vt323.clone(),
            lines: vec![
                StampLine::Clock { format: "%I:%M:%S %p".into() },
                StampLine::Date { format: "%b. %-d %Y".into(), uppercase: true },
            ],
            color: "white".into(),
            size: 0.075,
            corner: Corner::BottomLeft,
            shadow: true,
            glow: None,
        },
        StampStyle {
            id: "camcorder-date".into(),
            key: String::new(),
            name: "Camcorder, date only".into(),
            description: "The camcorder look without the clock.".into(),
            font: vt323,
            lines: vec![StampLine::Date { format: "%b. %-d %Y".into(), uppercase: true }],
            color: "white".into(),
            size: 0.075,
            corner: Corner::BottomLeft,
            shadow: true,
            glow: None,
        },
        StampStyle {
            id: "film".into(),
            key: String::new(),
            name: "Film camera".into(),
            description: "Orange seven-segment date, like a 35mm date-back.".into(),
            font: "DSEG7Classic-Bold.ttf".into(),
            lines: vec![StampLine::Date { format: "%y %-m %-d".into(), uppercase: false }],
            color: "#ff8a1f".into(),
            size: 0.05,
            corner: Corner::BottomLeft,
            shadow: false,
            glow: Some("#ff4d00@0.45".into()),
        },
        StampStyle {
            id: "none".into(),
            key: String::new(),
            name: "No stamp".into(),
            description: "Clean picture, no date or time.".into(),
            font: String::new(),
            lines: vec![],
            color: "white".into(),
            size: 0.0,
            corner: Corner::BottomRight,
            shadow: false,
            glow: None,
        },
    ]
}

pub fn find(id: &str) -> StampStyle {
    let all = presets();
    all.iter()
        .find(|s| s.id == id)
        .or_else(|| all.iter().find(|s| s.id == DEFAULT_STYLE))
        .cloned()
        .expect("default style exists")
}

/// ffmpeg filters plus the small text files they read.
///
/// ffmpeg must run with its working directory set to a folder that contains
/// the font and these files: relative names avoid all path-escaping problems
/// (Windows drive letters, quotes, spaces).
pub struct Rendered {
    pub filters: Vec<String>,
    pub files: Vec<(String, String)>,
}

pub fn render(style: &StampStyle, recorded_at: NaiveDateTime, height: u32) -> Rendered {
    let mut out = Rendered { filters: vec![], files: vec![] };
    if style.lines.is_empty() {
        return out;
    }
    let fs = (height as f64 * style.size).round().max(8.0);
    let line_h = (fs * 1.05).round();
    let x = match style.corner {
        Corner::BottomRight => "w-tw-w*0.04",
        Corner::BottomLeft => "w*0.04",
    };
    let n = style.lines.len();
    for (i, line) in style.lines.iter().enumerate() {
        let file = format!("stamp{i}.txt");
        let (text, expansion) = match line {
            StampLine::Date { format, uppercase } => {
                let t = recorded_at.format(format).to_string();
                (if *uppercase { t.to_uppercase() } else { t }, "none")
            }
            StampLine::Clock { format } => {
                // gmtime of "camera wall time as if UTC" prints that wall time back
                // unchanged, whatever time zone the computer is in.
                let epoch = recorded_at.and_utc().timestamp();
                (format!("%{{pts:gmtime:{epoch}:{}}}", format.replace(':', "\\:")), "normal")
            }
        };
        out.files.push((file.clone(), text));
        let from_bottom = (n - i) as f64 * line_h;
        let mut f = format!(
            "drawtext=fontfile={font}:textfile={file}:expansion={expansion}:fontsize={fs}:\
             fontcolor={color}:x={x}:y=h-h*0.05-{from_bottom}",
            font = style.font,
            color = style.color,
        );
        if style.shadow {
            let off = (fs / 18.0).round().max(1.0);
            f.push_str(&format!(":shadowcolor=black@0.75:shadowx={off}:shadowy={off}"));
        }
        if let Some(glow) = &style.glow {
            let bw = (fs / 12.0).round().max(1.0);
            f.push_str(&format!(":borderw={bw}:bordercolor={glow}"));
        }
        out.filters.push(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camcorder_lines() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 4, 1).unwrap().and_hms_opt(9, 5, 7).unwrap();
        let r = render(&find("camcorder"), t, 480);
        assert_eq!(r.filters.len(), 2);
        assert_eq!(r.files[1].1, "APR. 1 2026");
        assert!(r.files[0].1.starts_with("%{pts:gmtime:"));
        assert!(r.files[0].1.ends_with(":%I\\:%M\\:%S %p}"));
    }

    #[test]
    fn keys_track_the_look() {
        let a = find("camcorder");
        assert!(a.key.starts_with("camcorder-"));
        let mut b = a.clone();
        b.corner = Corner::BottomRight;
        assert_ne!(a.key, b.compute_key());
        assert_eq!(a.key, a.compute_key());
    }

    #[test]
    fn unknown_style_falls_back() {
        assert_eq!(find("nope").id, DEFAULT_STYLE);
        assert!(render(&find("none"), chrono::NaiveDateTime::default(), 480).filters.is_empty());
    }
}
