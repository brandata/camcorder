//! The library: one self-contained folder the user can move, back up or share.
//!
//! ```text
//! <Library>/
//!   Originals/2026/2026-04-11/2026-04-11 11.45.53 MOV001.MOD   untouched camera files (+ .MOI)
//!   Videos/2026/2026-04-11/2026-04-11 11.45.53.mp4             stamped, ready to watch
//!   Joined/<name>.mp4                                         days and groups joined into one video
//!   .camcorder/library.db                                     catalog (SQLite)
//!   .camcorder/thumbs/<id>.jpg
//! ```
//!
//! Originals are the source of truth; everything else can be regenerated.

use crate::Result;
use chrono::{Local, NaiveDateTime};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const ORIGINALS: &str = "Originals";
pub const VIDEOS: &str = "Videos";
pub const JOINED: &str = "Joined";
pub const META: &str = ".camcorder";
const TS: &str = "%Y-%m-%dT%H:%M:%S%.3f";

/// Schema migrations, applied in order. Append; never edit a shipped one.
const MIGRATIONS: &[&str] = &[r#"
    CREATE TABLE clips (
        id           INTEGER PRIMARY KEY,
        fingerprint  TEXT NOT NULL UNIQUE,
        hash         TEXT NOT NULL,
        recorded_at  TEXT NOT NULL,
        time_source  TEXT NOT NULL,
        duration_ms  INTEGER,
        format       TEXT NOT NULL,
        source_name  TEXT NOT NULL,
        original     TEXT NOT NULL,
        sidecars     TEXT NOT NULL DEFAULT '[]',
        video        TEXT,
        stamp        TEXT,
        thumb        TEXT,
        imported_at  TEXT NOT NULL
    );
    CREATE INDEX clips_recorded ON clips(recorded_at);
    CREATE TABLE groups (
        id          INTEGER PRIMARY KEY,
        name        TEXT NOT NULL,
        created_at  TEXT NOT NULL
    );
    CREATE TABLE group_clips (
        group_id  INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
        clip_id   INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
        PRIMARY KEY (group_id, clip_id)
    );
    CREATE TABLE exports (
        id          INTEGER PRIMARY KEY,
        name        TEXT NOT NULL,
        path        TEXT NOT NULL,
        clip_count  INTEGER NOT NULL,
        created_at  TEXT NOT NULL
    );
"#, r#"
    -- Deleted clips keep their row (without files) so future imports skip them.
    ALTER TABLE clips ADD COLUMN deleted_at TEXT;
"#];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: i64,
    pub recorded_at: NaiveDateTime,
    pub time_source: String,
    pub duration_ms: Option<i64>,
    pub format: String,
    pub source_name: String,
    pub original: String,
    pub video: Option<String>,
    pub stamp: Option<String>,
    pub thumb: Option<String>,
    pub sidecars: Vec<String>,
    /// BLAKE3 of the original, taken while importing.
    #[serde(skip)]
    pub hash: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: i64,
    pub name: String,
    pub clip_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub clip_count: i64,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    New,
    InLibrary,
    Deleted,
}

pub struct NewClip<'a> {
    pub fingerprint: &'a str,
    pub hash: &'a str,
    pub recorded_at: NaiveDateTime,
    pub time_source: &'a str,
    pub duration_ms: Option<u64>,
    pub format: &'a str,
    pub source_name: &'a str,
    pub original: &'a str,
    pub sidecars: &'a [String],
}

pub struct Library {
    root: PathBuf,
    conn: Connection,
}

impl Library {
    pub fn open(root: &Path) -> Result<Self> {
        let meta = root.join(META);
        std::fs::create_dir_all(&meta)?;
        let conn = Connection::open(meta.join("library.db"))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let lib = Self { root: root.to_path_buf(), conn };
        lib.migrate()?;
        Ok(lib)
    }

    fn migrate(&self) -> Result<()> {
        let version: i64 = self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            self.conn.execute_batch(&format!("BEGIN; {sql}; PRAGMA user_version={}; COMMIT;", i + 1))?;
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Absolute path of a library-relative path.
    pub fn abs(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Library-relative path with `/` separators (stable across systems).
    pub fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.root)
            .unwrap_or(p)
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Whether a card clip is already known: in the library, or deleted from it.
    pub fn fingerprint_state(&self, fp: &str) -> Result<Known> {
        let deleted: Option<Option<String>> = self
            .conn
            .query_row("SELECT deleted_at FROM clips WHERE fingerprint=?1", [fp], |r| r.get(0))
            .optional()?;
        Ok(match deleted {
            None => Known::New,
            Some(None) => Known::InLibrary,
            Some(Some(_)) => Known::Deleted,
        })
    }

    pub fn has_fingerprint(&self, fp: &str) -> Result<bool> {
        Ok(self.fingerprint_state(fp)? != Known::New)
    }

    /// Forget a clip's files (already moved away) but remember it was deleted.
    pub fn mark_deleted(&self, id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE clips SET deleted_at=?2, video=NULL, thumb=NULL, stamp=NULL WHERE id=?1",
            params![id, now()],
        )?;
        tx.execute("DELETE FROM group_clips WHERE clip_id=?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn insert_clip(&self, c: &NewClip) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO clips (fingerprint, hash, recorded_at, time_source, duration_ms, format,
                                source_name, original, sidecars, imported_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                c.fingerprint,
                c.hash,
                c.recorded_at.format(TS).to_string(),
                c.time_source,
                c.duration_ms.map(|d| d as i64),
                c.format,
                c.source_name,
                c.original,
                serde_json::to_string(c.sidecars).unwrap_or_else(|_| "[]".into()),
                now(),
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn clips(&self) -> Result<Vec<Clip>> {
        self.query_clips("SELECT * FROM clips WHERE deleted_at IS NULL ORDER BY recorded_at", [])
    }

    pub fn clips_by_ids(&self, ids: &[i64]) -> Result<Vec<Clip>> {
        let mut all = self.clips()?;
        all.retain(|c| ids.contains(&c.id));
        Ok(all)
    }

    /// Clips with no video yet, or (if `restamp`) whose video was made with a
    /// different style or an older version of it (`style_key`).
    pub fn clips_to_convert(&self, style_key: &str, restamp: bool) -> Result<Vec<Clip>> {
        if restamp {
            self.query_clips(
                "SELECT * FROM clips WHERE deleted_at IS NULL AND (video IS NULL OR stamp IS NOT ?1) ORDER BY recorded_at",
                [style_key],
            )
        } else {
            self.query_clips("SELECT * FROM clips WHERE deleted_at IS NULL AND video IS NULL ORDER BY recorded_at", [])
        }
    }

    pub fn set_video(&self, id: i64, video: &str, thumb: Option<&str>, stamp: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE clips SET video=?2, thumb=?3, stamp=?4 WHERE id=?1",
            params![id, video, thumb, stamp],
        )?;
        Ok(())
    }

    /// The stamped video is gone: forget it so "Add stamps" makes it again.
    pub fn clear_video(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE clips SET video=NULL, thumb=NULL, stamp=NULL WHERE id=?1", [id])?;
        Ok(())
    }

    fn query_clips<P: rusqlite::Params>(&self, sql: &str, p: P) -> Result<Vec<Clip>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(p, clip_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- groups ---------------------------------------------------------

    pub fn create_group(&self, name: &str, clip_ids: &[i64]) -> Result<i64> {
        self.conn.execute("INSERT INTO groups (name, created_at) VALUES (?1, ?2)", params![name, now()])?;
        let id = self.conn.last_insert_rowid();
        self.set_group_clips(id, clip_ids)?;
        Ok(id)
    }

    pub fn rename_group(&self, id: i64, name: &str) -> Result<()> {
        self.conn.execute("UPDATE groups SET name=?2 WHERE id=?1", params![id, name])?;
        Ok(())
    }

    pub fn delete_group(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM groups WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn set_group_clips(&self, id: i64, clip_ids: &[i64]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM group_clips WHERE group_id=?1", [id])?;
        for c in clip_ids {
            tx.execute("INSERT OR IGNORE INTO group_clips (group_id, clip_id) VALUES (?1, ?2)", [id, *c])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn groups(&self) -> Result<Vec<Group>> {
        let mut stmt = self.conn.prepare(
            "SELECT g.id, g.name, gc.clip_id FROM groups g
             LEFT JOIN group_clips gc ON gc.group_id = g.id
             LEFT JOIN clips c ON c.id = gc.clip_id
             ORDER BY g.created_at DESC, g.id, c.recorded_at",
        )?;
        let mut out: Vec<Group> = vec![];
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)))?;
        for row in rows {
            let (id, name, clip) = row?;
            if out.last().map(|g| g.id) != Some(id) {
                out.push(Group { id, name, clip_ids: vec![] });
            }
            if let Some(c) = clip {
                out.last_mut().expect("pushed").clip_ids.push(c);
            }
        }
        Ok(out)
    }

    // ---- exports --------------------------------------------------------

    pub fn add_export(&self, name: &str, path: &str, clip_count: usize) -> Result<()> {
        self.conn.execute(
            "INSERT INTO exports (name, path, clip_count, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![name, path, clip_count as i64, now()],
        )?;
        Ok(())
    }

    pub fn exports(&self) -> Result<Vec<Export>> {
        let mut stmt = self.conn.prepare("SELECT id, name, path, clip_count, created_at FROM exports ORDER BY id DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(Export {
                id: r.get(0)?,
                name: r.get(1)?,
                path: r.get(2)?,
                clip_count: r.get(3)?,
                created_at: parse_ts(&r.get::<_, String>(4)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(|e| self.abs(&e.path).is_file())
            .collect())
    }

    /// Consistent snapshot of the catalog, safe while the app is running.
    pub fn snapshot_db(&self, dest: &Path) -> Result<()> {
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p)?;
        }
        let tmp = crate::copy::part_path(dest);
        let _ = std::fs::remove_file(&tmp);
        self.conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
        std::fs::rename(&tmp, dest)?;
        Ok(())
    }
}

fn clip_from_row(r: &Row) -> rusqlite::Result<Clip> {
    Ok(Clip {
        id: r.get("id")?,
        recorded_at: parse_ts(&r.get::<_, String>("recorded_at")?),
        time_source: r.get("time_source")?,
        duration_ms: r.get("duration_ms")?,
        format: r.get("format")?,
        source_name: r.get("source_name")?,
        original: r.get("original")?,
        video: r.get("video")?,
        stamp: r.get("stamp")?,
        thumb: r.get("thumb")?,
        sidecars: serde_json::from_str(&r.get::<_, String>("sidecars")?).unwrap_or_default(),
        hash: r.get("hash")?,
    })
}

fn now() -> String {
    Local::now().naive_local().format(TS).to_string()
}

fn parse_ts(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, TS).unwrap_or_default()
}

/// `2026/2026-04-11`
pub fn day_dir(t: NaiveDateTime) -> String {
    t.format("%Y/%Y-%m-%d").to_string()
}

/// `2026-04-11 11.45.53` — sorts by time, valid on every file system.
pub fn time_name(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%d %H.%M.%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let t = chrono::NaiveDate::from_ymd_opt(2026, 4, 11).unwrap().and_hms_opt(11, 45, 53).unwrap();
        let id = lib
            .insert_clip(&NewClip {
                fingerprint: "fp",
                hash: "h",
                recorded_at: t,
                time_source: "camera",
                duration_ms: Some(3003),
                format: "mod",
                source_name: "MOV001.MOD",
                original: "Originals/x.MOD",
                sidecars: &[],
            })
            .unwrap();
        assert!(lib.has_fingerprint("fp").unwrap());
        assert_eq!(lib.clips().unwrap()[0].recorded_at, t);
        let g = lib.create_group("Birthday", &[id]).unwrap();
        assert_eq!(lib.groups().unwrap()[0].clip_ids, vec![id]);
        lib.delete_group(g).unwrap();
        assert!(lib.groups().unwrap().is_empty());
        let g = lib.create_group("Again", &[id]).unwrap();
        lib.mark_deleted(id).unwrap();
        assert!(lib.clips().unwrap().is_empty());
        assert_eq!(lib.fingerprint_state("fp").unwrap(), Known::Deleted);
        assert!(lib.groups().unwrap().iter().find(|x| x.id == g).unwrap().clip_ids.is_empty());
        // Re-opening must not re-run migrations.
        drop(lib);
        Library::open(dir.path()).unwrap();
    }
}
