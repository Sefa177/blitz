use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use rusqlite::params;

use crate::db::Db;
use crate::index::join_root_rel;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DupeGroup {
    pub size: u64,
    pub paths: Vec<std::path::PathBuf>,
}

const PREFIX: u64 = 64 * 1024;

pub fn duplicates(db: &Db) -> Result<Vec<DupeGroup>, String> {
    let mut stmt = db
        .conn
        .prepare(
            "SELECT size FROM files GROUP BY size HAVING COUNT(*) > 1 ORDER BY size DESC",
        )
        .map_err(|e| e.to_string())?;
    let sizes: Vec<i64> = stmt
        .query_map([], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    drop(stmt);

    let mut groups = Vec::new();
    for size in sizes {
        let mut stmt = db
            .conn
            .prepare(
                "SELECT r.path, f.rel FROM files f JOIN roots r ON r.id = f.root_id WHERE f.size = ?1",
            )
            .map_err(|e| e.to_string())?;
        let paths: Vec<std::path::PathBuf> = stmt
            .query_map(params![size], |r| {
                let root: Vec<u8> = r.get(0)?;
                let rel: Vec<u8> = r.get(1)?;
                Ok(join_root_rel(&root, &rel))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let paths = confirm(&paths, size)?;
        if paths.len() > 1 {
            groups.push(DupeGroup {
                size: size.max(0) as u64,
                paths,
            });
        }
    }
    Ok(groups)
}

fn confirm(paths: &[std::path::PathBuf], size: i64) -> Result<Vec<std::path::PathBuf>, String> {
    if size == 0 {
        return Ok(paths.to_vec());
    }
    let mut by_prefix: HashMap<[u8; 32], Vec<&Path>> = HashMap::new();
    for p in paths {
        let h = hash_prefix(p, PREFIX.min(size as u64)).map_err(|e| format!("{}: {e}", p.display()))?;
        by_prefix.entry(h).or_default().push(p);
    }
    let mut out = Vec::new();
    for group in by_prefix.into_values() {
        if group.len() < 2 {
            continue;
        }
        if (size as u64) <= PREFIX {
            out.extend(group.into_iter().map(|p| p.to_path_buf()));
            continue;
        }
        let mut by_full: HashMap<[u8; 32], Vec<&Path>> = HashMap::new();
        for p in group {
            let h = hash_file(p).map_err(|e| format!("{}: {e}", p.display()))?;
            by_full.entry(h).or_default().push(p);
        }
        for g in by_full.into_values() {
            if g.len() > 1 {
                out.extend(g.into_iter().map(|p| p.to_path_buf()));
            }
        }
    }
    out.sort();
    Ok(out)
}

fn hash_prefix(path: &Path, n: u64) -> std::io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut left = n;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 8192];
    while left > 0 {
        let take = left.min(buf.len() as u64) as usize;
        let read = file.read(&mut buf[..take])?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
        left -= read as u64;
    }
    Ok(*hasher.finalize().as_bytes())
}

fn hash_file(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(*hasher.finalize().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::index::index_tree;
    use std::fs;

    #[test]
    fn finds_identical_and_ignores_same_size_different_bytes() {
        let path = std::env::temp_dir().join(format!("blitz-d-{}", unique()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        let body = vec![7u8; 80 * 1024];
        fs::write(path.join("a.bin"), &body).unwrap();
        fs::write(path.join("b.bin"), &body).unwrap();
        let mut other = body.clone();
        other[70_000] ^= 0xff;
        fs::write(path.join("c.bin"), &other).unwrap();
        let db = Db::open(&path.join("t.db")).unwrap();
        index_tree(&db, &path).unwrap();
        let groups = duplicates(&db).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths.len(), 2);
        let _ = fs::remove_dir_all(&path);
    }

    fn unique() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }
}
