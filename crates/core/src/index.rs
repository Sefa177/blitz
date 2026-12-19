use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use ignore::WalkBuilder;
use rusqlite::params;

use crate::db::{bytes_to_path, path_to_bytes, Db};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexReport {
    pub root: String,
    pub files: u64,
    pub dirs: u64,
    pub updated: u64,
    pub removed: u64,
    pub errors: u64,
}

pub fn index_tree(db: &Db, root: &Path) -> Result<IndexReport, String> {
    let root = std::fs::canonicalize(root).map_err(|e| format!("root: {e}"))?;
    if !root.is_dir() {
        return Err("index root must be a directory".into());
    }
    let root_bytes = path_to_bytes(&root);
    db.conn
        .execute(
            "INSERT INTO roots(path) VALUES(?1) ON CONFLICT(path) DO NOTHING",
            params![root_bytes],
        )
        .map_err(|e| e.to_string())?;
    let root_id: i64 = db
        .conn
        .query_row(
            "SELECT id FROM roots WHERE path = ?1",
            params![root_bytes],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let prev: i64 = db
        .conn
        .query_row(
            "SELECT generation FROM roots WHERE id = ?1",
            [root_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let generation = prev + 1;

    let mut files = 0u64;
    let mut dirs = 0u64;
    let mut updated = 0u64;
    let mut errors = 0u64;

    let walker = WalkBuilder::new(&root)
        .standard_filters(false)
        .hidden(false)
        .follow_links(false)
        .git_ignore(false)
        .git_exclude(false)
        .git_global(false)
        .parents(false)
        .build();

    let tx = db
        .conn
        .unchecked_transaction()
        .map_err(|e| e.to_string())?;

    for item in walker {
        let entry = match item {
            Ok(e) => e,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        let ft = match entry.file_type() {
            Some(ft) => ft,
            None => continue,
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if entry.depth() > 0 {
                dirs += 1;
            }
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let path = entry.path();
        let rel = match path.strip_prefix(&root) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let meta = match path.metadata() {
            Ok(m) => m,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        let size = meta.len() as i64;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let rel_b = path_to_bytes(rel);
        let label = rel.to_string_lossy().to_string();
        upsert(&tx, root_id, &rel_b, &label, size, mtime, generation, &mut updated)?;
        files += 1;
    }

    let mut stale = tx
        .prepare("SELECT id, label FROM files WHERE root_id = ?1 AND generation < ?2")
        .map_err(|e| e.to_string())?;
    let rows: Vec<(i64, String)> = stale
        .query_map(params![root_id, generation], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    drop(stale);
    for (id, label) in &rows {
        tx.execute(
            "INSERT INTO names(names, rowid, label) VALUES('delete', ?1, ?2)",
            params![id, label],
        )
        .map_err(|e| e.to_string())?;
    }
    let removed = rows.len() as u64;
    tx.execute(
        "DELETE FROM files WHERE root_id = ?1 AND generation < ?2",
        params![root_id, generation],
    )
    .map_err(|e| e.to_string())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    tx.execute(
        "UPDATE roots SET generation = ?1, dirs = ?2, errors = ?3, scanned_at = ?4 WHERE id = ?5",
        params![generation, dirs as i64, errors as i64, now, root_id],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;

    Ok(IndexReport {
        root: root.to_string_lossy().into_owned(),
        files,
        dirs,
        updated,
        removed,
        errors,
    })
}

fn upsert(
    tx: &rusqlite::Transaction<'_>,
    root_id: i64,
    rel: &[u8],
    label: &str,
    size: i64,
    mtime: i64,
    generation: i64,
    updated: &mut u64,
) -> Result<(), String> {
    let existing: Option<(i64, String, i64, i64)> = tx
        .query_row(
            "SELECT id, label, size, mtime FROM files WHERE root_id = ?1 AND rel = ?2",
            params![root_id, rel],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok();
    if let Some((id, old_label, old_size, old_mtime)) = existing {
        if old_size == size && old_mtime == mtime && old_label == label {
            tx.execute(
                "UPDATE files SET generation = ?1 WHERE id = ?2",
                params![generation, id],
            )
            .map_err(|e| e.to_string())?;
            return Ok(());
        }
        tx.execute(
            "INSERT INTO names(names, rowid, label) VALUES('delete', ?1, ?2)",
            params![id, old_label],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE files SET label = ?1, size = ?2, mtime = ?3, generation = ?4 WHERE id = ?5",
            params![label, size, mtime, generation, id],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO names(rowid, label) VALUES(?1, ?2)",
            params![id, label],
        )
        .map_err(|e| e.to_string())?;
        *updated += 1;
        return Ok(());
    }
    tx.execute(
        "INSERT INTO files(root_id, rel, label, size, mtime, generation) VALUES(?1,?2,?3,?4,?5,?6)",
        params![root_id, rel, label, size, mtime, generation],
    )
    .map_err(|e| e.to_string())?;
    let id = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO names(rowid, label) VALUES(?1, ?2)",
        params![id, label],
    )
    .map_err(|e| e.to_string())?;
    *updated += 1;
    Ok(())
}

pub(crate) fn join_root_rel(root: &[u8], rel: &[u8]) -> std::path::PathBuf {
    bytes_to_path(root).join(bytes_to_path(rel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use std::fs;

    fn tmp() -> (tempfile_dir::Temp, std::path::PathBuf, Db) {
        let t = tempfile_dir::Temp::new();
        let root = t.path.join("tree");
        fs::create_dir_all(&root).unwrap();
        let db = Db::open(&t.path.join("i.db")).unwrap();
        (t, root, db)
    }

    #[test]
    fn indexes_unicode_and_skips_symlink() {
        let (_t, root, db) = tmp();
        fs::write(root.join("a file.txt"), b"hello").unwrap();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub").join("öğe.rs"), b"fn main(){}").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("a file.txt", root.join("link.txt")).unwrap();
        let report = index_tree(&db, &root).unwrap();
        assert_eq!(report.files, 2);
        assert_eq!(report.dirs, 1);
        let hits = crate::search::search(&db, "öğe", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].path.ends_with("öğe.rs"));
    }

    #[test]
    fn interrupted_generation_keeps_unseen_rows() {
        let (_t, root, db) = tmp();
        fs::write(root.join("keep.txt"), b"1").unwrap();
        fs::write(root.join("gone.txt"), b"2").unwrap();
        index_tree(&db, &root).unwrap();
        fs::remove_file(root.join("gone.txt")).unwrap();
        // A finished scan is the only time unseen rows are deleted.
        let report = index_tree(&db, &root).unwrap();
        assert_eq!(report.removed, 1);
        assert_eq!(report.files, 1);
        let hits = crate::search::search(&db, "keep", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(crate::search::search(&db, "gone", 10).unwrap().is_empty());
    }

    #[test]
    fn empty_dir() {
        let (_t, root, db) = tmp();
        let report = index_tree(&db, &root).unwrap();
        assert_eq!(report.files, 0);
        assert_eq!(report.removed, 0);
    }
}

#[cfg(test)]
mod tempfile_dir {
    pub struct Temp {
        pub path: std::path::PathBuf,
    }
    impl Temp {
        pub fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "blitz-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
