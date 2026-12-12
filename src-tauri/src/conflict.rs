use crate::error::AppError;
use crate::git::Git;
use crate::text;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictFile {
    pub relative: String,
    pub mine_preview: String,
    pub share_preview: String,
    pub html: bool,
}

#[derive(Default)]
struct Sides {
    mine: Option<String>,
    share: Option<String>,
}

pub fn export_after_merge(git: &Git, repo: &Path) -> Result<Vec<ConflictFile>, AppError> {
    let grouped = unmerged(git, repo)?;
    if grouped.is_empty() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for (rel, sides) in grouped {
        let (mine_rel, share_rel) = preview_pair(&rel);
        if let Some(sha) = &sides.mine {
            let bytes = git.cat_blob(repo, sha)?;
            write_rel(repo, &mine_rel, &bytes)?;
            write_rel(repo, &rel, &bytes)?;
        } else {
            write_rel(repo, &mine_rel, text::MINE_MISSING_FILE.as_bytes())?;
            let _ = fs::remove_file(repo.join(&rel));
        }
        if let Some(sha) = &sides.share {
            let bytes = git.cat_blob(repo, sha)?;
            write_rel(repo, &share_rel, &bytes)?;
        } else {
            write_rel(repo, &share_rel, text::SHARE_MISSING_FILE.as_bytes())?;
        }
        files.push(ConflictFile {
            html: is_html(&rel),
            relative: rel,
            mine_preview: mine_rel,
            share_preview: share_rel,
        });
    }
    ensure_exclude(git, repo, ".od-git-preview")?;
    ensure_exclude(git, repo, ".od-git.json")?;
    Ok(files)
}

pub fn use_share_version(git: &Git, repo: &Path, relative: &str) -> Result<(), AppError> {
    check_relative(relative)?;
    let grouped = unmerged(git, repo)?;
    let Some(sides) = grouped.get(relative) else {
        return Err(AppError::new(text::NOT_THIS_TIME));
    };
    if let Some(sha) = &sides.share {
        let bytes = git.cat_blob(repo, sha)?;
        write_rel(repo, relative, &bytes)?;
    } else {
        let _ = fs::remove_file(repo.join(relative));
    }
    Ok(())
}

pub fn complete_merge_commit(
    git: &Git,
    repo: &Path,
    message: &str,
    display_name: &str,
    slug: &str,
) -> Result<(), AppError> {
    if !merge_in_progress(git, repo)? {
        return Err(AppError::new(text::NOT_THIS_TIME));
    }
    let grouped = unmerged(git, repo)?;
    if let Some(path) = first_marker(repo, grouped.keys()) {
        return Err(AppError::new(format!("{}：{path}", text::MARKER)));
    }
    let paths: Vec<String> = grouped.into_keys().collect();
    if paths.is_empty() {
        return Err(AppError::new(text::NOTHING_TO_COMMIT));
    }
    git.ensure_identity(repo, display_name, &format!("{slug}@local"))?;
    let added = git.add(repo, &paths)?;
    if added.code != 0 {
        return Err(AppError::with_detail(
            text::NOT_THIS_TIME,
            added.stderr_str(),
        ));
    }
    let committed = git.commit(repo, message)?;
    if committed.code != 0 {
        return Err(AppError::with_detail(
            text::NOT_THIS_TIME,
            committed.stderr_str(),
        ));
    }
    let _ = fs::remove_dir_all(repo.join(".od-git-preview"));
    Ok(())
}

pub fn cancel_merge(git: &Git, repo: &Path) -> Result<(), AppError> {
    if !merge_in_progress(git, repo)? {
        let _ = fs::remove_dir_all(repo.join(".od-git-preview"));
        return Ok(());
    }
    let abort = git.merge_abort(repo)?;
    if abort.code != 0 {
        let reset = git.reset_merge(repo)?;
        if reset.code != 0 {
            return Err(AppError::with_detail(
                text::NOT_THIS_TIME,
                reset.stderr_str(),
            ));
        }
    }
    let _ = fs::remove_dir_all(repo.join(".od-git-preview"));
    Ok(())
}

pub fn merge_in_progress(git: &Git, repo: &Path) -> Result<bool, AppError> {
    let path = git.git_path(repo, "MERGE_HEAD")?;
    Ok(path.exists())
}

pub fn has_conflict_markers(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("<<<<<<<") || t.starts_with(">>>>>>>") || t == "=======" {
            return true;
        }
    }
    false
}

pub fn preview_rel(relative: &str, role: &str) -> String {
    let ext = Path::new(relative)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    format!(".od-git-preview/{relative}.{role}{ext}")
}

fn preview_pair(relative: &str) -> (String, String) {
    (
        preview_rel(relative, "我的版本"),
        preview_rel(relative, "共享版本"),
    )
}

fn is_html(relative: &str) -> bool {
    Path::new(relative)
        .extension()
        .map(|e| {
            let e = e.to_string_lossy();
            e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm")
        })
        .unwrap_or(false)
}

fn first_marker<'a>(repo: &Path, paths: impl Iterator<Item = &'a String>) -> Option<String> {
    for rel in paths {
        let path = repo.join(rel);
        let Ok(bytes) = fs::read(&path) else { continue };
        if has_conflict_markers(&bytes) {
            return Some(rel.clone());
        }
    }
    None
}

fn unmerged(git: &Git, repo: &Path) -> Result<BTreeMap<String, Sides>, AppError> {
    let out = git.ls_unmerged(repo)?;
    if out.code != 0 {
        return Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()));
    }
    let mut grouped: BTreeMap<String, Sides> = BTreeMap::new();
    for rec in out.stdout.split(|b| *b == 0) {
        if rec.is_empty() {
            continue;
        }
        let rec = String::from_utf8_lossy(rec);
        let Some((meta, path)) = rec.split_once('\t') else {
            continue;
        };
        let mut parts = meta.split_whitespace();
        let _mode = parts.next();
        let sha = parts.next().unwrap_or("").to_string();
        let stage: u8 = parts.next().unwrap_or("0").parse().unwrap_or(0);
        if path.is_empty() || stage == 0 || path.split(['/', '\\']).any(|p| p == "..") {
            continue;
        }
        let entry = grouped.entry(path.to_string()).or_default();
        if stage == 2 {
            entry.mine = Some(sha);
        } else if stage == 3 {
            entry.share = Some(sha);
        }
    }
    Ok(grouped)
}

pub fn ensure_exclude(git: &Git, repo: &Path, line: &str) -> Result<(), AppError> {
    let path = git.git_path(repo, "info/exclude")?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| AppError::with_detail(text::NOT_THIS_TIME, e.to_string()))?;
    }
    let existing = fs::read_to_string(&path).unwrap_or_default();
    if existing.lines().any(|l| l.trim() == line) {
        return Ok(());
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(line);
    next.push('\n');
    fs::write(&path, next)
        .map_err(|e| AppError::with_detail(text::NOT_THIS_TIME, e.to_string()))?;
    Ok(())
}

fn write_rel(repo: &Path, relative: &str, bytes: &[u8]) -> Result<(), AppError> {
    check_relative(relative)?;
    let path = repo.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| AppError::with_detail(text::NOT_THIS_TIME, e.to_string()))?;
    }
    fs::write(path, bytes).map_err(|e| AppError::with_detail(text::NOT_THIS_TIME, e.to_string()))
}

fn check_relative(relative: &str) -> Result<(), AppError> {
    if relative.is_empty()
        || relative.starts_with('/')
        || relative.starts_with('\\')
        || relative.split(['/', '\\']).any(|p| p == "..")
    {
        return Err(AppError::new(text::NOT_THIS_TIME));
    }
    Ok(())
}

pub fn exclude_path(git: &Git, repo: &Path) -> Result<PathBuf, AppError> {
    git.git_path(repo, "info/exclude")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_names_keep_the_extension() {
        assert_eq!(
            preview_rel("src/page.html", "我的版本"),
            ".od-git-preview/src/page.html.我的版本.html"
        );
        assert_eq!(
            preview_rel("src/page.html", "共享版本"),
            ".od-git-preview/src/page.html.共享版本.html"
        );
        assert_eq!(
            preview_rel("README", "我的版本"),
            ".od-git-preview/README.我的版本"
        );
    }

    #[test]
    fn markers_block_a_file_that_still_has_them() {
        assert!(has_conflict_markers("<<<<<<< mine\n".as_bytes()));
        assert!(has_conflict_markers("=======\n".as_bytes()));
        assert!(has_conflict_markers(">>>>>>> share\n".as_bytes()));
        assert!(!has_conflict_markers(b"<p>mine</p>\n"));
    }
}
