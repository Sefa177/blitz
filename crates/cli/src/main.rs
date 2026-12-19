use std::path::PathBuf;
use std::process::ExitCode;

use blitz_core::{
    default_db_path, duplicates, execute, index_tree, plan_delete, plan_rename, search, stats, Db,
    VERSION,
};

fn usage() -> String {
    format!(
        "\
blitz {VERSION}
usage:
  blitz index <directory> [--db PATH]
  blitz search <query> [--db PATH] [--limit N]
  blitz dupes [--db PATH]
  blitz stats [--db PATH]
  blitz rm --yes <file>... [--db PATH]
  blitz mv --yes <from> <to>
  blitz --version | --help"
    )
}

fn run(args: &[String]) -> Result<String, String> {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(usage());
    }
    if args.iter().any(|a| a == "-V" || a == "--version") && args.len() == 1 {
        return Ok(format!("blitz {VERSION}"));
    }
    let (db_path, rest) = take_db(args)?;
    let cmd = rest.first().map(String::as_str).unwrap_or("");
    match cmd {
        "index" => {
            let dir = rest.get(1).ok_or_else(|| usage())?;
            let db = Db::open(&db_path)?;
            let report = index_tree(&db, PathBuf::from(dir).as_path())?;
            Ok(format!(
                "indexed {}\nfiles {}  dirs {}  changed {}  removed {}  errors {}",
                report.root, report.files, report.dirs, report.updated, report.removed, report.errors
            ))
        }
        "search" => {
            let q = rest.get(1).ok_or_else(|| usage())?;
            let limit = take_limit(&rest)?;
            let db = Db::open(&db_path)?;
            let hits = search(&db, q, limit)?;
            if hits.is_empty() {
                return Ok("no matches".into());
            }
            Ok(hits
                .iter()
                .map(|h| format!("{}\t{}", h.size, h.path.display()))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "dupes" => {
            let db = Db::open(&db_path)?;
            let groups = duplicates(&db)?;
            if groups.is_empty() {
                return Ok("no duplicates".into());
            }
            let mut lines = Vec::new();
            for g in groups {
                lines.push(format!("# {} bytes", g.size));
                for p in g.paths {
                    lines.push(format!("  {}", p.display()));
                }
            }
            Ok(lines.join("\n"))
        }
        "stats" => {
            let db = Db::open(&db_path)?;
            let s = stats(&db)?;
            let ext = if s.top_ext.is_empty() {
                "-".into()
            } else {
                s.top_ext
                    .iter()
                    .map(|(e, n)| format!("{e}:{n}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            Ok(format!(
                "roots {}\nfiles {}\ndirs {}\nbytes {}\nextensions {}",
                s.roots, s.files, s.dirs, s.bytes, ext
            ))
        }
        "rm" => {
            if !rest.iter().any(|a| a == "--yes") {
                return Err("rm requires --yes (preview is the plan printed on success)".into());
            }
            let files: Vec<&str> = rest
                .iter()
                .skip(1)
                .filter(|a| *a != "--yes")
                .map(String::as_str)
                .collect();
            let plan = plan_delete(&files.iter().map(PathBuf::from).collect::<Vec<_>>())?;
            let preview = plan
                .ops
                .iter()
                .map(|op| match op {
                    blitz_core::Op::Delete { path } => format!("delete {}", path.display()),
                    blitz_core::Op::Rename { from, to } => {
                        format!("rename {} -> {}", from.display(), to.display())
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            execute(&plan, true)?;
            Ok(preview)
        }
        "mv" => {
            if !rest.iter().any(|a| a == "--yes") {
                return Err("mv requires --yes".into());
            }
            let pos: Vec<&str> = rest
                .iter()
                .skip(1)
                .filter(|a| *a != "--yes")
                .map(String::as_str)
                .collect();
            if pos.len() != 2 {
                return Err(usage());
            }
            let plan = plan_rename(PathBuf::from(pos[0]).as_path(), PathBuf::from(pos[1]).as_path())?;
            execute(&plan, true)?;
            Ok(format!("rename {} -> {}", pos[0], pos[1]))
        }
        other => Err(format!("unknown command: {other}\n{}", usage())),
    }
}

fn take_db(args: &[String]) -> Result<(PathBuf, Vec<String>), String> {
    let mut db = default_db_path();
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--db" {
            let p = args.get(i + 1).ok_or_else(|| "--db needs a path".to_string())?;
            db = PathBuf::from(p);
            i += 2;
            continue;
        }
        rest.push(args[i].clone());
        i += 1;
    }
    Ok((db, rest))
}

fn take_limit(args: &[String]) -> Result<usize, String> {
    let mut limit = 100usize;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--limit" {
            let n = args.get(i + 1).ok_or_else(|| "--limit needs a number".to_string())?;
            limit = n.parse().map_err(|_| format!("bad limit: {n}"))?;
        }
        i += 1;
    }
    Ok(limit)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn help_and_version() {
        assert!(run(&[]).unwrap().contains("usage:"));
        assert!(run(&["--version".into()]).unwrap().starts_with("blitz "));
        assert!(run(&["--nope".into()]).is_err());
    }
}
