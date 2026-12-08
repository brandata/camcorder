//! `.MOI` sidecar files written by Panasonic and JVC Everio MOD/TOD camcorders.
//!
//! Layout (big-endian), verified against Panasonic SDR/HDD samples:
//!
//! | offset | size | meaning                                      |
//! |--------|------|----------------------------------------------|
//! | 0x00   | 2    | version, ASCII `"V6"`                         |
//! | 0x02   | 4    | size of this file in bytes                    |
//! | 0x06   | 2    | year                                          |
//! | 0x08   | 1    | month                                         |
//! | 0x09   | 1    | day                                           |
//! | 0x0A   | 1    | hour                                          |
//! | 0x0B   | 1    | minute                                        |
//! | 0x0C   | 2    | milliseconds into the minute (0–59999)        |
//! | 0x0E   | 4    | clip duration in milliseconds                 |
//! | 0x80   | 1    | low nibble: 0/1 = 4:3, 4/5 = 16:9; high: 4 NTSC, 5 PAL |
//!
//! Byte 0x80 is the reliable shape. Panasonic (and, by many reports, JVC)
//! cameras set to 16:9 record anamorphic video whose MPEG-2 stream still says
//! 4:3; only the MOI knows. Confirmed on a Panasonic set to 16:9: every clip
//! holds 0x44 and looks right only when shown at 16:9. Same reading as
//! ExifTool's MOI module.
//!
//! The camera's clock is local wall time with no time zone.

use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, PartialEq)]
pub struct MoiInfo {
    pub recorded_at: NaiveDateTime,
    pub duration_ms: u32,
    /// Raw byte 0x80 (aspect / TV system), see above.
    pub format_byte: Option<u8>,
}

impl MoiInfo {
    /// Display aspect ratio the camera recorded, if the MOI says.
    pub fn display_aspect(&self) -> Option<f64> {
        match self.format_byte? & 0x0f {
            0 | 1 => Some(4.0 / 3.0),
            4 | 5 => Some(16.0 / 9.0),
            _ => None,
        }
    }
}

/// Aspect ratio from the `.MOI`/`.TOI` beside a `.MOD`/`.TOD` (same name), if any.
pub fn sidecar_aspect(video: &std::path::Path) -> Option<f64> {
    ["MOI", "moi", "TOI", "toi"].iter().find_map(|ext| {
        let bytes = std::fs::read(video.with_extension(ext)).ok()?;
        parse(&bytes)?.display_aspect()
    })
}

pub fn parse(bytes: &[u8]) -> Option<MoiInfo> {
    if bytes.len() < 0x12 || bytes[0] != b'V' {
        return None;
    }
    let be16 = |o: usize| u16::from_be_bytes([bytes[o], bytes[o + 1]]);
    let year = be16(0x06) as i32;
    let (month, day, hour, minute) = (bytes[0x08], bytes[0x09], bytes[0x0A], bytes[0x0B]);
    let ms_in_minute = be16(0x0C) as u32;
    let duration_ms = u32::from_be_bytes([bytes[0x0E], bytes[0x0F], bytes[0x10], bytes[0x11]]);

    if !(1990..=2100).contains(&year) || ms_in_minute >= 60_000 {
        return None;
    }
    let recorded_at = NaiveDate::from_ymd_opt(year, month as u32, day as u32)?.and_hms_milli_opt(
        hour as u32,
        minute as u32,
        ms_in_minute / 1000,
        ms_in_minute % 1000,
    )?;
    let format_byte = bytes.get(0x80).copied();
    Some(MoiInfo { recorded_at, duration_ms, format_byte })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(header: &[u8]) -> Vec<u8> {
        let mut v = vec![0u8; 0x90];
        v[..header.len()].copy_from_slice(header);
        v[0x80] = 0x44;
        v
    }

    #[test]
    fn parses_panasonic_sample() {
        // First 0x12 bytes of MOV001.MOI from a Panasonic HDD camcorder.
        let b = sample(&[
            0x56, 0x36, 0x00, 0x00, 0x01, 0x1f, 0x07, 0xea, 0x04, 0x0b, 0x0b, 0x2d, 0xcf, 0x08,
            0x00, 0x00, 0x0b, 0xbb,
        ]);
        let info = parse(&b).unwrap();
        assert_eq!(info.recorded_at.to_string(), "2026-04-11 11:45:53");
        assert_eq!(info.duration_ms, 3003);
        assert_eq!(info.format_byte, Some(0x44));
        assert_eq!(info.display_aspect(), Some(16.0 / 9.0));
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(b"nope").is_none());
        assert!(parse(&[b'V'; 0x20]).is_none());
    }
}
