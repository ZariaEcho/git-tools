use crate::text;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct LocalCand {
    pub path: String,
    pub title: Option<String>,
    pub name: String,
    pub marker_remote: Option<String>,
}

#[derive(Clone, Debug)]
pub struct RemoteCand {
    pub path: String,
    pub title: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct ExistingPair {
    pub local: String,
    pub remote: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub local: String,
    pub remote: String,
    pub reason: String,
    pub linked: bool,
}

#[derive(Clone, Debug)]
pub struct MatchOut {
    pub suggestions: Vec<Suggestion>,
    pub unmatched_local: Vec<String>,
    pub unmatched_remote: Vec<String>,
}

pub fn suggest(
    locals: &[LocalCand],
    remotes: &[RemoteCand],
    existing: &[ExistingPair],
) -> MatchOut {
    let mut used_l = vec![false; locals.len()];
    let mut used_r = vec![false; remotes.len()];
    let mut suggestions = Vec::new();
    let mut edges = Vec::new();

    for (li, local) in locals.iter().enumerate() {
        for (ri, remote) in remotes.iter().enumerate() {
            if existing
                .iter()
                .any(|pair| pair.local == local.path && pair.remote == remote.path)
            {
                edges.push((li, ri));
            }
        }
    }
    take(
        &mut edges,
        locals,
        remotes,
        &mut used_l,
        &mut used_r,
        &mut suggestions,
        text::REASON_CONFIG,
        true,
    );

    for (li, local) in locals.iter().enumerate() {
        if used_l[li] {
            continue;
        }
        let Some(marker) = &local.marker_remote else {
            continue;
        };
        for (ri, remote) in remotes.iter().enumerate() {
            if !used_r[ri] && marker == &remote.path {
                edges.push((li, ri));
            }
        }
    }
    take(
        &mut edges,
        locals,
        remotes,
        &mut used_l,
        &mut used_r,
        &mut suggestions,
        text::REASON_MARKER,
        false,
    );

    for (li, local) in locals.iter().enumerate() {
        if used_l[li] {
            continue;
        }
        let Some(title) = norm_title(local.title.as_deref()) else {
            continue;
        };
        for (ri, remote) in remotes.iter().enumerate() {
            if used_r[ri] {
                continue;
            }
            if norm_title(remote.title.as_deref()).as_deref() == Some(title.as_str()) {
                edges.push((li, ri));
            }
        }
    }
    let mut titled_l = vec![false; locals.len()];
    let mut titled_r = vec![false; remotes.len()];
    for (li, ri) in &edges {
        titled_l[*li] = true;
        titled_r[*ri] = true;
    }
    take(
        &mut edges,
        locals,
        remotes,
        &mut used_l,
        &mut used_r,
        &mut suggestions,
        text::REASON_TITLE,
        false,
    );

    for (li, local) in locals.iter().enumerate() {
        if used_l[li] || titled_l[li] {
            continue;
        }
        for (ri, remote) in remotes.iter().enumerate() {
            if used_r[ri] || titled_r[ri] {
                continue;
            }
            if titles_disagree(&local.title, &remote.title) {
                continue;
            }
            if !local.name.is_empty() && local.name.eq_ignore_ascii_case(&remote.name) {
                edges.push((li, ri));
            }
        }
    }
    take(
        &mut edges,
        locals,
        remotes,
        &mut used_l,
        &mut used_r,
        &mut suggestions,
        text::REASON_DIR,
        false,
    );

    MatchOut {
        unmatched_local: locals
            .iter()
            .enumerate()
            .filter(|(index, _)| !used_l[*index])
            .map(|(_, local)| local.path.clone())
            .collect(),
        unmatched_remote: remotes
            .iter()
            .enumerate()
            .filter(|(index, _)| !used_r[*index])
            .map(|(_, remote)| remote.path.clone())
            .collect(),
        suggestions,
    }
}

pub fn read_title(dir: &Path) -> Option<String> {
    if let Some(text) = read_named(dir, "DESIGN.md", 64 * 1024) {
        if let Some(title) = design_title(&text) {
            return Some(title);
        }
    }
    if let Some(text) = read_named(dir, "index.html", 256 * 1024) {
        if let Some(title) = html_title(&text) {
            return Some(title);
        }
    }
    None
}

pub fn design_title(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') {
            continue;
        }
        let rest = trimmed.trim_start_matches('#').trim();
        if !rest.is_empty() {
            return Some(rest.to_string());
        }
    }
    None
}

pub fn html_title(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let after = &text[start..];
    let gt = after.find('>')?;
    let rest = &after[gt + 1..];
    let lower_rest = rest.to_ascii_lowercase();
    let end = lower_rest.find("</title>")?;
    let inner = rest[..end].replace('\n', " ");
    let inner = inner.trim();
    if inner.is_empty() {
        None
    } else {
        Some(
            inner
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&#39;", "'"),
        )
    }
}

pub fn unique_title_pairs(locals: &[LocalCand], remotes: &[RemoteCand]) -> Vec<(String, String)> {
    let mut local_hits: HashMap<String, Vec<String>> = HashMap::new();
    let mut remote_hits: HashMap<String, Vec<String>> = HashMap::new();
    for local in locals {
        let Some(title) = norm_title(local.title.as_deref()) else {
            continue;
        };
        local_hits
            .entry(title)
            .or_default()
            .push(local.path.clone());
    }
    for remote in remotes {
        let Some(title) = norm_title(remote.title.as_deref()) else {
            continue;
        };
        remote_hits
            .entry(title)
            .or_default()
            .push(remote.path.clone());
    }
    let mut pairs = Vec::new();
    for (title, local_paths) in &local_hits {
        let Some(remote_paths) = remote_hits.get(title) else {
            continue;
        };
        if local_paths.len() == 1 && remote_paths.len() == 1 {
            pairs.push((local_paths[0].clone(), remote_paths[0].clone()));
        }
    }
    pairs.sort();
    pairs
}

fn take(
    edges: &mut Vec<(usize, usize)>,
    locals: &[LocalCand],
    remotes: &[RemoteCand],
    used_l: &mut [bool],
    used_r: &mut [bool],
    suggestions: &mut Vec<Suggestion>,
    reason: &str,
    linked: bool,
) {
    for (li, ri) in unique_pairs(edges) {
        if used_l[li] || used_r[ri] {
            continue;
        }
        used_l[li] = true;
        used_r[ri] = true;
        suggestions.push(Suggestion {
            local: locals[li].path.clone(),
            remote: remotes[ri].path.clone(),
            reason: reason.to_string(),
            linked,
        });
    }
    edges.clear();
}

fn unique_pairs(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut local_count: HashMap<usize, usize> = HashMap::new();
    let mut remote_count: HashMap<usize, usize> = HashMap::new();
    for (local, remote) in pairs {
        *local_count.entry(*local).or_insert(0) += 1;
        *remote_count.entry(*remote).or_insert(0) += 1;
    }
    pairs
        .iter()
        .copied()
        .filter(|(local, remote)| local_count[local] == 1 && remote_count[remote] == 1)
        .collect()
}

fn norm_title(title: Option<&str>) -> Option<String> {
    let text = title?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_lowercase())
    }
}

fn titles_disagree(left: &Option<String>, right: &Option<String>) -> bool {
    match (norm_title(left.as_deref()), norm_title(right.as_deref())) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    }
}

fn read_named(dir: &Path, name: &str, limit: usize) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    let path = entries.flatten().find(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(name)
    })?;
    let bytes = fs::read(path.path()).ok()?;
    let take = bytes.len().min(limit);
    Some(String::from_utf8_lossy(&bytes[..take]).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(path: &str, title: Option<&str>, name: &str) -> LocalCand {
        LocalCand {
            path: path.into(),
            title: title.map(str::to_string),
            name: name.into(),
            marker_remote: None,
        }
    }

    fn remote(path: &str, title: Option<&str>, name: &str) -> RemoteCand {
        RemoteCand {
            path: path.into(),
            title: title.map(str::to_string),
            name: name.into(),
        }
    }

    #[test]
    fn different_titles_fail_then_same_title_passes() {
        let missed = suggest(
            &[local("/l/abc123", Some("甲"), "abc123")],
            &[remote("/r/abc123", Some("乙"), "abc123")],
            &[],
        );
        eprintln!("fail suggestions {}", missed.suggestions.len());
        assert!(missed.suggestions.is_empty());
        assert_eq!(missed.unmatched_local, vec!["/l/abc123".to_string()]);
        assert_eq!(missed.unmatched_remote, vec!["/r/abc123".to_string()]);

        let hit = suggest(
            &[local("/l/id1", Some("品牌站"), "id1")],
            &[remote("/r/brand", Some("  品牌站 "), "brand")],
            &[],
        );
        eprintln!("pass {}", hit.suggestions[0].reason);
        assert_eq!(hit.suggestions.len(), 1);
        assert_eq!(hit.suggestions[0].reason, text::REASON_TITLE);
        assert!(hit.unmatched_local.is_empty());
    }

    #[test]
    fn tied_titles_stay_unmatched() {
        let out = suggest(
            &[local("/l/a", Some("同名"), "a")],
            &[
                remote("/r/1", Some("同名"), "1"),
                remote("/r/2", Some("同名"), "2"),
            ],
            &[],
        );
        assert!(out.suggestions.is_empty());
    }

    #[test]
    fn titles_from_design_and_html() {
        assert_eq!(design_title("# 品牌站\n\n正文").as_deref(), Some("品牌站"));
        assert_eq!(
            html_title("<html><title> 品牌站 </title></html>").as_deref(),
            Some("品牌站")
        );
    }
}
