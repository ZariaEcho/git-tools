use crate::config::{self, MarkerFile, ProjectRecord, Store};
use crate::conflict;
use crate::error::AppError;
use crate::git::{Git, GitOutput};
use crate::pathcanon::{path_str, PathCanon};
use crate::slug;
use crate::status;
use crate::text;
use std::fs;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug)]
pub struct Linked {
    pub project_id: String,
    pub local_path: String,
    pub remote_path: String,
    pub visible_branch: String,
    pub user_branch: String,
}

pub fn confirm(
    git: &Git,
    canon: &PathCanon,
    store: &mut Store,
    local: &Path,
    remote: &Path,
    share_root: &str,
    username: &str,
    display_name: &str,
) -> Result<Linked, AppError> {
    let local_key = canon.remote_url(&path_str(local));
    let remote_key = canon.remote_url(&path_str(remote));
    let root_key = canon.remote_url(share_root);
    git.set_share_root(Some(root_key.clone()));
    if canon.same(&local_key, &remote_key) || canon.is_inside(&local_key, &root_key) {
        return Err(AppError::new(format!(
            "{}\n{}",
            text::BLOCK_TITLE,
            text::BLOCK_BODY
        )));
    }
    if !canon.is_inside(&remote_key, &root_key) {
        return Err(AppError::new(text::OUTSIDE_ROOT));
    }
    if local.join(".git").exists() {
        let origin = git.remote_url(local)?;
        if origin.code == 0 && !canon.same(&origin.stdout_str(), &remote_key) {
            return Err(AppError::new(text::OTHER_HISTORY));
        }
    }
    let user_branch = slug::user_branch(username);
    let visible = prepare_share(
        git,
        remote,
        display_name,
        &format!("{}@local", slug::slug(username)),
    )?;
    prepare_local(git, local, &remote_key, &visible, &user_branch)?;
    let project_id = config::read_marker(local)
        .map(|marker| marker.project_id)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let linked = Linked {
        project_id: project_id.clone(),
        local_path: local_key,
        remote_path: remote_key.clone(),
        visible_branch: visible.clone(),
        user_branch: user_branch.clone(),
    };
    store.upsert_project(ProjectRecord {
        project_id: project_id.clone(),
        local_path: linked.local_path.clone(),
        remote_path: linked.remote_path.clone(),
        visible_branch: visible.clone(),
        user_branch: user_branch.clone(),
    });
    store.save()?;
    config::write_marker(
        local,
        &MarkerFile {
            project_id,
            remote_path: remote_key,
            visible_branch: visible,
            user_branch,
        },
    )?;
    conflict::ensure_exclude(git, local, ".od-git.json")?;
    conflict::ensure_exclude(git, local, ".od-git-preview")?;
    Ok(linked)
}

fn prepare_share(git: &Git, remote: &Path, name: &str, email: &str) -> Result<String, AppError> {
    if git.is_bare(remote)? {
        return Err(AppError::new(text::BARE));
    }
    if !remote.join(".git").exists() {
        let files = project_files(remote)?;
        git.bootstrap_share(remote, &files, text::BOOTSTRAP_MESSAGE, name, email)?;
        set_receive(git, remote)?;
        return Ok("main".into());
    }
    let branch = git.current_branch(remote)?;
    share_git_ok(remote, &branch)?;
    let branch = branch.stdout_str();
    if branch.is_empty() || branch == "HEAD" {
        return Err(AppError::new(text::NOT_ON_BRANCH));
    }
    set_receive(git, remote)?;
    let status = git.status(remote)?;
    share_git_ok(remote, &status)?;
    if status::porcelain_any(&status.stdout_str()) {
        return Err(AppError::new(text::SHARE_DIRTY_LINK));
    }
    Ok(branch)
}

fn prepare_local(
    git: &Git,
    local: &Path,
    remote_key: &str,
    visible: &str,
    user_branch: &str,
) -> Result<(), AppError> {
    if !local.join(".git").exists() {
        fs::create_dir_all(local)
            .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
        must(git.init_local(local)?)?;
        must(git.remote_add(local, remote_key)?)?;
        must(git.fetch(local)?)?;
        point_user_branch(git, local, visible, user_branch, false)?;
        return Ok(());
    }
    let origin = git.remote_url(local)?;
    if origin.code != 0 {
        must(git.remote_add(local, remote_key)?)?;
    } else if !git.canon().same(&origin.stdout_str(), remote_key) {
        return Err(AppError::new(text::OTHER_HISTORY));
    }
    must(git.fetch(local)?)?;
    let remote_ref = format!("origin/{visible}");
    let remote_head = git.rev_parse(local, &remote_ref)?;
    share_git_ok(remote_repo_from_url(remote_key), &remote_head)?;
    let head = git.rev_parse(local, "HEAD")?;
    if head.code == 0 {
        let base = git.merge_base(local, "HEAD", &remote_ref)?;
        if base.code != 0 {
            return Err(AppError::new(text::OTHER_HISTORY));
        }
    }
    let current = git.current_branch(local)?;
    let already = current.code == 0 && current.stdout_str() == user_branch;
    point_user_branch(git, local, visible, user_branch, already)
}

fn point_user_branch(
    git: &Git,
    local: &Path,
    visible: &str,
    user_branch: &str,
    already: bool,
) -> Result<(), AppError> {
    if already {
        return Ok(());
    }
    let user_remote = format!("origin/{user_branch}");
    let user_has = git.rev_parse(local, &user_remote)?;
    let target = if user_has.code == 0 {
        user_has.stdout_str()
    } else {
        let main = git.rev_parse(local, &format!("origin/{visible}"))?;
        share_git_ok(local, &main)?;
        main.stdout_str()
    };
    let local_ref = format!("refs/heads/{user_branch}");
    let exists = git.rev_parse(local, &local_ref)?;
    if exists.code != 0 {
        must(git.update_ref(local, &local_ref, &target)?)?;
    }
    must(git.symbolic_ref(local, "HEAD", &local_ref)?)?;
    must(git.read_tree(local, "HEAD")?)?;
    Ok(())
}

fn set_receive(git: &Git, repo: &Path) -> Result<(), AppError> {
    match git.config_get(repo, "receive.denyCurrentBranch")? {
        Some(value) if value != "updateInstead" => {
            return Err(AppError::new(text::RECEIVE_CONFLICT));
        }
        None => {
            must(git.config_set(repo, "receive.denyCurrentBranch", "updateInstead")?)?;
        }
        Some(_) => {}
    }
    match git.config_get(repo, "receive.denyNonFastForwards")? {
        Some(value) if !is_config_true(&value) => {
            return Err(AppError::new(text::RECEIVE_CONFLICT));
        }
        None => {
            must(git.config_set(repo, "receive.denyNonFastForwards", "true")?)?;
        }
        Some(_) => {}
    }
    Ok(())
}

fn is_config_true(value: &str) -> bool {
    matches!(value.to_ascii_lowercase().as_str(), "true" | "yes" | "on")
}

fn share_git_ok(repo: &Path, out: &GitOutput) -> Result<(), AppError> {
    if out.code == 0 {
        Ok(())
    } else {
        Err(crate::git::share_git_error(repo, out))
    }
}

fn remote_repo_from_url(url: &str) -> &Path {
    Path::new(url)
}

fn must(out: GitOutput) -> Result<(), AppError> {
    if out.code == 0 {
        Ok(())
    } else {
        Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()))
    }
}

fn project_files(root: &Path) -> Result<Vec<String>, AppError> {
    let mut out = Vec::new();
    walk_files(root, root, &mut out)?;
    out.sort();
    Ok(out)
}

fn walk_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), AppError> {
    let entries = fs::read_dir(dir)
        .map_err(|err| AppError::with_detail(text::UNREADABLE, err.to_string()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == ".git" || name == "node_modules" || name == ".od-git-preview" {
            continue;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk_files(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}
