use crate::error::AppError;
use crate::git::Git;
use crate::pathcanon::{self, path_str};
use crate::text;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn find_projects(git: &Git, root: &Path) -> Result<Vec<PathBuf>, AppError> {
    let Some(root) = pathcanon::first_readable_dir(&path_str(root)) else {
        return Err(AppError::new(text::ROOT_UNREADABLE));
    };
    let root_key = fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = vec![(root.to_path_buf(), 0u32)];
    while let Some((dir, depth)) = stack.pop() {
        let canon = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !seen.insert(canon.clone()) {
            continue;
        }
        if depth > 0 && depth <= 4 && is_project(git, &dir) {
            hits.push(dir.clone());
            continue;
        }
        if depth >= 4 {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "node_modules"
                || name == ".git"
                || name == ".od-git-preview"
                || name.eq_ignore_ascii_case("dist")
            {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                let Ok(target) = fs::canonicalize(&path) else {
                    continue;
                };
                if !target.starts_with(&root_key) {
                    continue;
                }
                stack.push((path, depth + 1));
                continue;
            }
            if meta.is_dir() {
                stack.push((path, depth + 1));
            }
        }
    }
    hits.sort();
    Ok(hits)
}

fn is_project(git: &Git, dir: &Path) -> bool {
    has_named(dir, "index.html")
        || has_named(dir, "DESIGN.md")
        || (dir.join(".git").exists() && !git.is_bare(dir).unwrap_or(false))
}
fn has_named(dir: &Path, name: &str) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(name)
            && entry.path().is_file()
    })
}
