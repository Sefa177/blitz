use std::collections::HashMap;

use crate::db::Db;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stats {
    pub files: u64,
    pub bytes: u64,
    pub dirs: u64,
    pub roots: u64,
    pub top_ext: Vec<(String, u64)>,
}

pub fn stats(db: &Db) -> Result<Stats, String> {
    let (files, bytes): (i64, i64) = db
        .conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM files",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let dirs: i64 = db
        .conn
        .query_row("SELECT COALESCE(SUM(dirs), 0) FROM roots", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let roots: i64 = db
        .conn
        .query_row("SELECT COUNT(*) FROM roots", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let mut stmt = db
        .conn
        .prepare("SELECT label FROM files")
        .map_err(|e| e.to_string())?;
    let mut ext = HashMap::<String, u64>::new();
    let labels = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    for label in labels {
        let label = label.map_err(|e| e.to_string())?;
        let key = extension(&label);
        *ext.entry(key).or_default() += 1;
    }
    let mut top_ext: Vec<_> = ext.into_iter().collect();
    top_ext.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    top_ext.truncate(8);
    Ok(Stats {
        files: files.max(0) as u64,
        bytes: bytes.max(0) as u64,
        dirs: dirs.max(0) as u64,
        roots: roots.max(0) as u64,
        top_ext,
    })
}

fn extension(label: &str) -> String {
    let name = label.rsplit(['/', '\\']).next().unwrap_or(label);
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            ext.chars().take(16).collect::<String>().to_ascii_lowercase()
        }
        _ => "(none)".into(),
    }
}
