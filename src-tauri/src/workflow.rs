use crate::clock;
use crate::conflict::{self, ConflictFile};
use crate::error::AppError;
use crate::git::Git;
use crate::guard;
use crate::pathcanon::path_str;
use crate::status::{self, porcelain_any, porcelain_dirty};
use crate::text;
use chrono::{DateTime, Local};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Project {
    pub local: PathBuf,
    pub remote: PathBuf,
    pub share_root: String,
    pub visible_branch: String,
    pub user_branch: String,
    pub worktree: PathBuf,
    pub display_name: String,
    pub slug: String,
}

#[derive(Clone, Debug)]
pub struct ChangeFile {
    pub path: String,
    pub bytes: u64,
    pub large: bool,
    pub checked_by_default: bool,
}

#[derive(Clone, Debug)]
pub enum Flow {
    Done { message: String },
    Conflict { files: Vec<ConflictFile> },
    Blocked { message: String },
}

pub fn is_large(bytes: u64) -> bool {
    bytes > text::LARGE_FILE_BYTES
}

pub fn list_changes(git: &Git, repo: &Path) -> Result<Vec<ChangeFile>, AppError> {
    let out = git.status(repo)?;
    if out.code != 0 {
        return Err(AppError::new(text::UNREADABLE));
    }
    let mut files = Vec::new();
    for path in status::porcelain_paths(&out.stdout_str()) {
        if status::ignored_status_path(&path) {
            continue;
        }
        let bytes = fs::metadata(repo.join(&path)).map(|m| m.len()).unwrap_or(0);
        let large = is_large(bytes);
        files.push(ChangeFile {
            path,
            bytes,
            large,
            checked_by_default: !large,
        });
    }
    Ok(files)
}

pub fn pull(git: &Git, project: &Project) -> Result<Flow, AppError> {
    if blocked(git, project) {
        return Ok(blocked_flow());
    }
    if !on_user_branch(git, project)? {
        return Err(AppError::new(text::WRONG_BRANCH));
    }
    if local_dirty(git, &project.local)? {
        return Err(AppError::new(text::PULL_FIRST));
    }
    merge_visible(git, project)
}

pub fn commit(
    git: &Git,
    project: &Project,
    paths: &[String],
    note: &str,
    now: DateTime<Local>,
) -> Result<Flow, AppError> {
    if blocked(git, project) {
        return Ok(blocked_flow());
    }
    if conflict::merge_in_progress(git, &project.local)? {
        return Err(AppError::new(text::CONFLICT));
    }
    if paths.is_empty() {
        return Err(AppError::new(text::NOTHING_TO_COMMIT));
    }
    for path in paths {
        if status::ignored_status_path(path) {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        if let Ok(bytes) = fs::read(project.local.join(path)) {
            if conflict::has_conflict_markers(&bytes) {
                return Err(AppError::new(format!("{}：{path}", text::MARKER)));
            }
        }
    }
    let email_name = project.display_name.clone();
    git.ensure_identity(
        &project.local,
        &email_name,
        &format!("{}@local", project.slug),
    )?;
    let added = git.add(&project.local, paths)?;
    if added.code != 0 {
        return Err(AppError::with_detail(
            text::NOT_THIS_TIME,
            added.stderr_str(),
        ));
    }
    let message = clock::commit_message(now, note);
    let committed = git.commit(&project.local, &message)?;
    if committed.code != 0 {
        return Err(AppError::with_detail(
            text::NOTHING_TO_COMMIT,
            committed.stderr_str(),
        ));
    }
    Ok(Flow::Done {
        message: text::COMMITTED.to_string(),
    })
}

pub fn push_personal(git: &Git, project: &Project) -> Result<Flow, AppError> {
    if blocked(git, project) {
        return Ok(blocked_flow());
    }
    if !on_user_branch(git, project)? {
        return Err(AppError::new(text::WRONG_BRANCH));
    }
    let out = git.push(&project.local, &project.user_branch, true)?;
    if out.code != 0 {
        if push_rejected(&out.stderr_str()) {
            return Err(AppError::new(text::PUSH_REJECTED));
        }
        return Err(AppError::with_detail(text::UNREADABLE, out.stderr_str()));
    }
    let message = if out.stderr_str().to_lowercase().contains("up-to-date")
        || out.stdout_str().to_lowercase().contains("up-to-date")
    {
        text::PUSH_UNCHANGED
    } else {
        text::PUSHED
    };
    Ok(Flow::Done {
        message: message.to_string(),
    })
}

pub fn handover(git: &Git, project: &Project) -> Result<Flow, AppError> {
    if blocked(git, project) {
        return Ok(blocked_flow());
    }
    if !on_user_branch(git, project)? {
        return Err(AppError::new(text::WRONG_BRANCH));
    }
    if local_dirty(git, &project.local)? {
        return Err(AppError::new(text::COMMIT_FIRST_HAND));
    }
    if share_is_dirty(git, &project.remote)? {
        return Ok(Flow::Blocked {
            message: format!("{}\n{}", text::SHARE_DIRTY, text::WONT_TAKE),
        });
    }
    for attempt in 1..=2 {
        match merge_visible(git, project)? {
            Flow::Conflict { files } => return Ok(Flow::Conflict { files }),
            Flow::Blocked { message } => return Ok(Flow::Blocked { message }),
            Flow::Done { .. } => {}
        }
        match push_personal(git, project)? {
            Flow::Done { .. } => {}
            other => return Ok(other),
        }
        if !contains_visible(git, project)? {
            abort_worktree(git, project);
            if attempt == 2 {
                return Err(AppError::new(text::HAND_STOP));
            }
            continue;
        }
        if let Err(err) = ensure_worktree(git, project) {
            abort_worktree(git, project);
            if attempt == 2 {
                return Err(err);
            }
            continue;
        }
        let merged = git.merge(&project.worktree, &project.user_branch)?;
        if merged.code != 0 {
            abort_worktree(git, project);
            if attempt == 2 {
                return Err(AppError::new(text::HAND_STOP));
            }
            continue;
        }
        let pushed = git.push(&project.worktree, &project.visible_branch, false)?;
        if pushed.code != 0 {
            if attempt == 2 {
                let message = if push_rejected(&pushed.stderr_str()) {
                    text::MAIN_MOVED
                } else {
                    text::HAND_STOP
                };
                return Err(AppError::new(message));
            }
            continue;
        }
        return Ok(Flow::Done {
            message: text::HANDED.to_string(),
        });
    }
    Err(AppError::new(text::HAND_STOP))
}

pub fn finish_conflict(
    git: &Git,
    project: &Project,
    note: &str,
    now: DateTime<Local>,
) -> Result<(), AppError> {
    if blocked(git, project) {
        return Err(AppError::new(text::BLOCK_TITLE));
    }
    conflict::complete_merge_commit(
        git,
        &project.local,
        &clock::commit_message(now, note),
        &project.display_name,
        &project.slug,
    )
}

fn merge_visible(git: &Git, project: &Project) -> Result<Flow, AppError> {
    let fetched = git.fetch(&project.local)?;
    if fetched.code != 0 {
        return Err(AppError::new(text::UNREADABLE));
    }
    let rev = format!("origin/{}", project.visible_branch);
    let merged = git.merge(&project.local, &rev)?;
    if merged.code == 0 {
        let message = if merged.stdout_str().contains("Already up to date") {
            text::ALREADY_LATEST
        } else {
            "共享文件夹的新版本已经合进你的分支"
        };
        return Ok(Flow::Done {
            message: message.to_string(),
        });
    }
    if conflict::merge_in_progress(git, &project.local)? {
        let files = conflict::export_after_merge(git, &project.local)?;
        return Ok(Flow::Conflict { files });
    }
    Err(AppError::with_detail(
        text::NOT_THIS_TIME,
        merged.stderr_str(),
    ))
}

fn ensure_worktree(git: &Git, project: &Project) -> Result<(), AppError> {
    if project.worktree.join(".git").exists() {
        if conflict::merge_in_progress(git, &project.worktree)? {
            abort_worktree(git, project);
        }
        let ff = git.merge_ff_only(
            &project.worktree,
            &format!("origin/{}", project.visible_branch),
        )?;
        if ff.code != 0 {
            return Err(AppError::new(text::HAND_STOP));
        }
        return Ok(());
    }
    if let Some(parent) = project.worktree.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| AppError::with_detail(text::NOT_THIS_TIME, e.to_string()))?;
    }
    let local_main = format!("refs/heads/{}", project.visible_branch);
    let has = git.rev_parse(&project.local, &local_main)?;
    if has.code != 0 {
        let sha = git.rev_parse(
            &project.local,
            &format!("origin/{}", project.visible_branch),
        )?;
        if sha.code != 0 {
            return Err(AppError::new(text::UNREADABLE));
        }
        let updated = git.update_ref(&project.local, &local_main, &sha.stdout_str())?;
        if updated.code != 0 {
            return Err(AppError::with_detail(text::HAND_STOP, updated.stderr_str()));
        }
    }
    let added = git.worktree_add(&project.local, &project.worktree, &project.visible_branch)?;
    if added.code != 0 {
        return Err(AppError::with_detail(text::HAND_STOP, added.stderr_str()));
    }
    let ff = git.merge_ff_only(
        &project.worktree,
        &format!("origin/{}", project.visible_branch),
    )?;
    if ff.code != 0 {
        return Err(AppError::new(text::HAND_STOP));
    }
    Ok(())
}

fn abort_worktree(git: &Git, project: &Project) {
    if !project.worktree.join(".git").exists() {
        return;
    }
    if conflict::merge_in_progress(git, &project.worktree).unwrap_or(false) {
        if git
            .merge_abort(&project.worktree)
            .map(|o| o.code != 0)
            .unwrap_or(true)
        {
            let _ = git.reset_merge(&project.worktree);
        }
    }
}

fn contains_visible(git: &Git, project: &Project) -> Result<bool, AppError> {
    let fetched = git.fetch(&project.local)?;
    if fetched.code != 0 {
        return Err(AppError::new(text::UNREADABLE));
    }
    let out = git.merge_base_ancestor(
        &project.local,
        &format!("origin/{}", project.visible_branch),
        "HEAD",
    )?;
    Ok(out.code == 0)
}

fn blocked(git: &Git, project: &Project) -> bool {
    guard::blocks(
        git.canon(),
        &path_str(&project.local),
        &project.share_root,
        &[path_str(&project.remote)],
    )
}

fn blocked_flow() -> Flow {
    Flow::Blocked {
        message: format!("{}\n{}", text::BLOCK_TITLE, text::BLOCK_BODY),
    }
}

fn on_user_branch(git: &Git, project: &Project) -> Result<bool, AppError> {
    let out = git.current_branch(&project.local)?;
    if out.code != 0 {
        return Err(AppError::new(text::UNREADABLE));
    }
    Ok(out.stdout_str() == project.user_branch)
}

fn local_dirty(git: &Git, repo: &Path) -> Result<bool, AppError> {
    let out = git.status(repo)?;
    if out.code != 0 {
        return Err(AppError::new(text::UNREADABLE));
    }
    Ok(porcelain_dirty(&out.stdout_str()))
}

fn share_is_dirty(git: &Git, repo: &Path) -> Result<bool, AppError> {
    let out = git.status(repo)?;
    if out.code != 0 {
        return Err(AppError::new(text::UNREADABLE));
    }
    Ok(porcelain_any(&out.stdout_str()))
}

fn push_rejected(stderr: &str) -> bool {
    let s = stderr.to_lowercase();
    s.contains("rejected") || s.contains("non-fast-forward") || s.contains("fetch first")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifty_megabytes_is_not_yet_large() {
        assert!(!is_large(text::LARGE_FILE_BYTES));
        assert!(is_large(text::LARGE_FILE_BYTES + 1));
    }
}
