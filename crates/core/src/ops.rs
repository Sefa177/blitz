use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Delete { path: std::path::PathBuf },
    Rename { from: std::path::PathBuf, to: std::path::PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub ops: Vec<Op>,
}

pub fn plan_delete(paths: &[impl AsRef<Path>]) -> Result<Plan, String> {
    if paths.is_empty() {
        return Err("nothing to delete".into());
    }
    let mut ops = Vec::new();
    for p in paths {
        let path = p.as_ref();
        if path.is_dir() {
            return Err(format!("refusing to delete directory {}", path.display()));
        }
        if !path.is_file() {
            return Err(format!("not a file: {}", path.display()));
        }
        ops.push(Op::Delete {
            path: path.to_path_buf(),
        });
    }
    Ok(Plan { ops })
}

pub fn plan_rename(from: &Path, to: &Path) -> Result<Plan, String> {
    if !from.is_file() {
        return Err(format!("not a file: {}", from.display()));
    }
    if to.exists() {
        return Err(format!("refusing to overwrite {}", to.display()));
    }
    if to.as_os_str().is_empty() {
        return Err("empty destination".into());
    }
    Ok(Plan {
        ops: vec![Op::Rename {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
        }],
    })
}

/// Execute a previously built plan. `confirm` must be true. Never overwrites.
pub fn execute(plan: &Plan, confirm: bool) -> Result<(), String> {
    if !confirm {
        return Err("refusing to run without confirmation".into());
    }
    for op in &plan.ops {
        match op {
            Op::Delete { path } => {
                if path.is_dir() {
                    return Err(format!("refusing to delete directory {}", path.display()));
                }
                std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            Op::Rename { from, to } => {
                if to.exists() {
                    return Err(format!("refusing to overwrite {}", to.display()));
                }
                if let Some(parent) = to.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("{}: {e}", parent.display()))?;
                    }
                }
                std::fs::rename(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn rename_never_overwrites_and_needs_confirm() {
        let dir = std::env::temp_dir().join(format!("blitz-op-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        assert!(plan_rename(&a, &b).is_err());
        let dest = dir.join("c.txt");
        let plan = plan_rename(&a, &dest).unwrap();
        assert!(execute(&plan, false).is_err());
        execute(&plan, true).unwrap();
        assert!(dest.is_file());
        assert!(!a.exists());
        let del = plan_delete(&[dest.as_path()]).unwrap();
        execute(&del, true).unwrap();
        assert!(plan_delete(&[dir.as_path()]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
