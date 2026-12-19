use rusqlite::params;

use crate::db::Db;
use crate::index::join_root_rel;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: std::path::PathBuf,
    pub size: u64,
}

pub fn search(db: &Db, query: &str, limit: usize) -> Result<Vec<Hit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("empty query".into());
    }
    let limit = limit.clamp(1, 10_000) as i64;
    if q.chars().count() < 3 {
        let like = format!("%{}%", escape_like(q));
        let mut stmt = db
            .conn
            .prepare(
                "SELECT r.path, f.rel, f.size
                 FROM files f JOIN roots r ON r.id = f.root_id
                 WHERE f.label LIKE ?1 ESCAPE '\\'
                 ORDER BY f.label
                 LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        return map_hits(&mut stmt, params![like, limit]);
    }
    let match_q = format!("\"{}\"", q.replace('"', "\"\""));
    let mut stmt = db
        .conn
        .prepare(
            "SELECT r.path, f.rel, f.size
             FROM names n
             JOIN files f ON f.id = n.rowid
             JOIN roots r ON r.id = f.root_id
             WHERE names MATCH ?1
             ORDER BY f.label
             LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    map_hits(&mut stmt, params![match_q, limit])
}

fn map_hits(
    stmt: &mut rusqlite::Statement<'_>,
    params: impl rusqlite::Params,
) -> Result<Vec<Hit>, String> {
    let rows = stmt
        .query_map(params, |r| {
            let root: Vec<u8> = r.get(0)?;
            let rel: Vec<u8> = r.get(1)?;
            let size: i64 = r.get(2)?;
            Ok(Hit {
                path: join_root_rel(&root, &rel),
                size: size.max(0) as u64,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn escape_like(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::index::index_tree;
    use std::fs;

    #[test]
    fn short_query_uses_like() {
        let path = std::env::temp_dir().join(format!("blitz-s-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("ab.txt"), b"x").unwrap();
        fs::write(path.join("zz.txt"), b"y").unwrap();
        let db = Db::open(&path.join("t.db")).unwrap();
        index_tree(&db, &path).unwrap();
        let hits = search(&db, "ab", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(search(&db, "%", 10).unwrap().is_empty());
        let _ = fs::remove_dir_all(&path);
    }
}
