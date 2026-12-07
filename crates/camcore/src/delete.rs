//! Delete clips: their files go to the system Trash (recoverable), and the
//! library remembers them so the next import from the same card skips them.

use crate::library::Library;
use crate::Result;
use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub deleted: usize,
    pub failed: Vec<String>,
}

pub fn delete_clips(lib: &Library, ids: &[i64]) -> Result<DeleteResult> {
    let mut result = DeleteResult::default();
    for clip in lib.clips_by_ids(ids)? {
        let files: Vec<_> = std::iter::once(&clip.original)
            .chain(&clip.sidecars)
            .chain(clip.video.as_ref())
            .chain(clip.thumb.as_ref())
            .map(|rel| lib.abs(rel))
            .filter(|p| p.exists())
            .collect();
        // Never fall back to permanent deletion: if the Trash refuses, keep the clip.
        match trash::delete_all(&files) {
            Ok(()) => {
                lib.mark_deleted(clip.id)?;
                result.deleted += 1;
            }
            Err(e) => result.failed.push(format!("{}: {e}", clip.source_name)),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    /// Touches the real Trash, so it only runs on request:
    /// `cargo test -p camcore -- --ignored trash_round_trip`
    #[test]
    #[ignore]
    fn trash_round_trip() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/trash-test");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("camcore-trash-test.txt");
        std::fs::write(&f, b"x").unwrap();
        trash::delete(&f).unwrap();
        assert!(!f.exists());
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let items: Vec<_> = trash::os_limited::list()
                .unwrap()
                .into_iter()
                .filter(|i| i.name == "camcore-trash-test.txt")
                .collect();
            assert!(!items.is_empty(), "file should be in the Trash");
            trash::os_limited::purge_all(items).unwrap();
        }
    }
}
