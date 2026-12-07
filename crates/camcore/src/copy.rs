//! Verified file copy: hash while copying, re-read the copy, compare, then
//! move into place. A half-written or corrupt file never gets the final name.

use crate::{Cancel, Error, Result};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const CHUNK: usize = 1 << 20;

/// Copy `src` to `dst` and return the BLAKE3 hash (hex) of the contents.
pub fn copy_verified(
    src: &Path,
    dst: &Path,
    cancel: &Cancel,
    mut on_bytes: impl FnMut(u64),
) -> Result<String> {
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = part_path(dst);
    let result = (|| {
        let mut input = File::open(src)?;
        let mut output = File::create(&tmp)?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = vec![0u8; CHUNK];
        loop {
            cancel.check()?;
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            output.write_all(&buf[..n])?;
            on_bytes(n as u64);
        }
        output.sync_all()?;
        drop(output);
        let expected = hasher.finalize();
        if hash_file(&tmp)? != expected {
            return Err(Error::VerifyFailed(src.into()));
        }
        Ok(expected.to_hex().to_string())
    })();
    match result {
        Ok(hash) => {
            std::fs::rename(&tmp, dst)?;
            if let Ok(t) = std::fs::metadata(src).and_then(|m| m.modified()) {
                set_modified(dst, t);
            }
            Ok(hash)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Best effort: a wrong file date is not worth failing a copy over.
pub fn set_modified(path: &Path, t: std::time::SystemTime) {
    if let Ok(f) = File::options().write(true).open(path) {
        let _ = f.set_times(std::fs::FileTimes::new().set_modified(t));
    }
}

pub fn hash_file(path: &Path) -> Result<blake3::Hash> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(File::open(path)?)?;
    Ok(hasher.finalize())
}

/// Like [`hash_file`], but can be stopped and reports bytes read (for big files).
pub fn hash_file_progress(path: &Path, cancel: &Cancel, mut on_bytes: impl FnMut(u64)) -> Result<blake3::Hash> {
    let mut input = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        cancel.check()?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            return Ok(hasher.finalize());
        }
        hasher.update(&buf[..n]);
        on_bytes(n as u64);
    }
}

pub fn part_path(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// `name.ext`, or `name 2.ext`, `name 3.ext`… — the first that does not exist.
pub fn unique_path(p: &Path) -> PathBuf {
    if !p.exists() {
        return p.to_path_buf();
    }
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = p.extension().and_then(|s| s.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    (2..)
        .map(|i| p.with_file_name(format!("{stem} {i}{ext}")))
        .find(|c| !c.exists())
        .expect("unbounded")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_and_verifies() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.bin");
        std::fs::write(&src, vec![7u8; 3 * CHUNK + 5]).unwrap();
        let dst = dir.path().join("sub/b.bin");
        let mut seen = 0;
        let h = copy_verified(&src, &dst, &Cancel::new(), |n| seen += n).unwrap();
        assert_eq!(seen, 3 * CHUNK as u64 + 5);
        assert_eq!(h, hash_file(&src).unwrap().to_hex().to_string());
        assert!(!part_path(&dst).exists());
        assert_eq!(unique_path(&dst), dir.path().join("sub/b 2.bin"));
    }

    #[test]
    fn cancel_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.bin");
        std::fs::write(&src, b"hello").unwrap();
        let c = Cancel::new();
        c.cancel();
        let dst = dir.path().join("b.bin");
        assert!(matches!(copy_verified(&src, &dst, &c, |_| {}), Err(Error::Cancelled)));
        assert!(!dst.exists() && !part_path(&dst).exists());
    }
}
