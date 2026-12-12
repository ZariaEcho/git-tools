use crate::pathcanon::{path_str, PathCanon};
use crate::text;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub struct OdScan<'a> {
    pub appdata: &'a Path,
    pub added: &'a [PathBuf],
    pub linked: &'a [PathBuf],
    pub canon: &'a PathCanon,
    pub share_root: &'a str,
}

pub struct OdFound {
    pub paths: Vec<PathBuf>,
    pub hint: String,
}

pub fn find_local(scan: &OdScan<'_>) -> OdFound {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    let auto = open_design_projects(scan.appdata);
    let hint = if auto.is_empty() {
        text::NO_AUTO_LOCAL.to_string()
    } else {
        String::new()
    };
    for path in auto
        .into_iter()
        .chain(scan.added.iter().cloned())
        .chain(scan.linked.iter().cloned())
    {
        push_local(&mut paths, &mut seen, scan, path);
    }
    paths.sort();
    OdFound { paths, hint }
}

fn push_local(
    paths: &mut Vec<PathBuf>,
    seen: &mut HashSet<String>,
    scan: &OdScan<'_>,
    path: PathBuf,
) {
    if !path.is_dir() || hidden_local_name(&path) {
        return;
    }
    let text = path_str(&path);
    if !scan.share_root.is_empty() && scan.canon.is_inside(&text, scan.share_root) {
        return;
    }
    let key = scan.canon.key(&text);
    if key.is_empty() || !seen.insert(key) {
        return;
    }
    paths.push(path);
}

fn hidden_local_name(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return true;
    };
    let name = name.to_string_lossy();
    if name.starts_with('.') {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.contains("od-pull-stage") || lower.contains("vela-stage")
}

fn open_design_projects(appdata: &Path) -> Vec<PathBuf> {
    let namespaces = appdata.join("Open Design").join("namespaces");
    let Ok(entries) = fs::read_dir(&namespaces) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let projects = entry.path().join("data").join("projects");
        let Ok(children) = fs::read_dir(&projects) else {
            continue;
        };
        for child in children.flatten() {
            if child.path().is_dir() {
                found.push(child.path());
            }
        }
    }
    found
}
