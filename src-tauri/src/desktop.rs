use crate::config;
use crate::configstore::{self, SavedProject, Store};
use crate::conflict;
use crate::error::AppError;
use crate::git::Git;
use crate::guard;
use crate::link;
use crate::odscan;
use crate::pairing;
use crate::pathcanon::{self, path_str, PathCanon};
use crate::sharescan;
use crate::slug;
use crate::status::{self, Signals};
use crate::text;
use crate::workflow::{self, Flow, Project};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionView {
    pub enabled: bool,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeView {
    pub path: String,
    pub bytes: u64,
    pub large: bool,
    pub checked_by_default: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeRow {
    pub project_id: String,
    pub name: String,
    pub sentence: String,
    pub screen: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeView {
    pub share_root: String,
    pub notice: String,
    pub projects: Vec<HomeRow>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub project_id: String,
    pub name: String,
    pub local_path: String,
    pub remote_path: String,
    pub sentence: String,
    pub emphasis: String,
    pub pull: ActionView,
    pub commit: ActionView,
    pub push: ActionView,
    pub handover: ActionView,
    pub changes: Vec<ChangeView>,
    pub resume: String,
    pub resume_sentence: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictItemView {
    pub relative: String,
    pub mine_preview: String,
    pub share_preview: String,
    pub mine_path: String,
    pub share_path: String,
    pub html: bool,
    pub using_share: bool,
    pub missing_mine: bool,
    pub missing_share: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictView {
    pub project_id: String,
    pub name: String,
    pub local_path: String,
    pub heading: String,
    pub items: Vec<ConflictItemView>,
    pub marker_path: String,
    pub marker_sentence: String,
    pub open_design: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockView {
    pub title: String,
    pub body: String,
    pub extra: Vec<String>,
    pub action: String,
    pub local_path: String,
    pub project_id: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    pub path: String,
    pub title: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionView {
    pub local_path: String,
    pub remote_path: String,
    pub local_title: String,
    pub remote_title: String,
    pub reason: String,
    pub linked: bool,
    pub project_id: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanView {
    pub share_root: String,
    pub notice: String,
    pub suggestions: Vec<SuggestionView>,
    pub locals: Vec<FolderView>,
    pub remotes: Vec<FolderView>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlSource {
    pub html: String,
    pub directory: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "screen", rename_all = "camelCase")]
pub enum Opened {
    Project { project: ProjectView },
    Conflict { conflict: ConflictView },
    Block { block: BlockView },
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FlowDone {
    Done { message: String, resume: String },
    Conflict { message: String },
    Blocked { message: String },
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LinkDone {
    Linked { project_id: String },
    Blocked { block: BlockView },
}

pub struct Host {
    pub git: Git,
    pub store: Store,
    pub git_ok: bool,
}

impl Host {
    pub fn boot() -> Self {
        let store = Store::new(configstore::config_dir());
        let root = load_cfg(&store)
            .ok()
            .and_then(|cfg| cfg.data.share_root)
            .unwrap_or_default();
        let log_dir = configstore::local_data_dir().join("logs");
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("odgit"));
        let share = if root.is_empty() { None } else { Some(root) };
        match crate::git::resolve_program_git(&exe, None) {
            Ok(bin) => Self {
                git: Git::new(bin, log_dir, PathCanon::system(), share),
                store,
                git_ok: true,
            },
            Err(_) => Self {
                git: Git::new(missing_mingit(&exe), log_dir, PathCanon::system(), share),
                store,
                git_ok: false,
            },
        }
    }
}

fn missing_mingit(exe: &Path) -> PathBuf {
    exe.parent()
        .unwrap_or(Path::new("."))
        .join("mingit")
        .join("cmd")
        .join("git.exe")
}

pub fn home_view(git: &Git, store: &Store, git_ok: bool) -> HomeView {
    sync_root(git, store);
    let root = git.share_root().unwrap_or_default();
    let projects = loaded_projects(git, store);
    let mut rows = Vec::new();
    for saved in projects {
        let project = to_project(&saved, &root);
        let (sentence, screen) = row_state(git, git_ok, &project);
        rows.push(HomeRow {
            project_id: saved.project_id,
            name: saved.name,
            sentence: sentence.to_string(),
            screen: screen.to_string(),
        });
    }
    let notice = if !git_ok {
        text::NO_GIT_BUNDLE.to_string()
    } else if root.is_empty() {
        text::NEED_SHARE_ROOT.to_string()
    } else {
        String::new()
    };
    HomeView {
        share_root: root,
        notice,
        projects: rows,
    }
}

pub fn open_project(git: &Git, store: &Store, git_ok: bool, id: &str) -> Result<Opened, AppError> {
    let (saved, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return Ok(Opened::Block {
            block: block_for_saved(git, store, git_ok, &saved)?,
        });
    }
    if git_ok && conflict::merge_in_progress(git, &project.local).unwrap_or(false) {
        return Ok(Opened::Conflict {
            conflict: conflict_view(git, &saved, &project)?,
        });
    }
    Ok(Opened::Project {
        project: project_view(git, store, git_ok, &saved, &project)?,
    })
}

pub fn block_view(git: &Git, store: &Store, git_ok: bool, id: &str) -> Result<BlockView, AppError> {
    let (saved, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return block_for_saved(git, store, git_ok, &saved);
    }
    let mut view = block_for_paths(
        git,
        store,
        git_ok,
        &path_str(&project.remote),
        &path_str(&project.remote),
    );
    view.project_id = saved.project_id.clone();
    if view.local_path.is_empty() {
        view.action = "open-local".to_string();
        view.local_path = path_str(&project.local);
    }
    Ok(view)
}

pub fn do_pull(git: &Git, store: &Store, git_ok: bool, id: &str) -> Result<FlowDone, AppError> {
    ensure_git(git_ok)?;
    let (_, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return Ok(stopped());
    }
    match workflow::pull(git, &project)? {
        Flow::Done { message } => {
            clear_resume(store, id)?;
            Ok(FlowDone::Done {
                message,
                resume: String::new(),
            })
        }
        Flow::Conflict { .. } => {
            set_pending(store, id, "pull")?;
            clear_resume(store, id)?;
            Ok(FlowDone::Conflict {
                message: text::CONFLICT.to_string(),
            })
        }
        Flow::Blocked { message } => Ok(FlowDone::Blocked { message }),
    }
}

pub fn do_commit(
    git: &Git,
    store: &Store,
    git_ok: bool,
    id: &str,
    paths: &[String],
    note: &str,
) -> Result<FlowDone, AppError> {
    ensure_git(git_ok)?;
    let (_, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return Ok(stopped());
    }
    match workflow::commit(git, &project, paths, note, chrono::Local::now())? {
        Flow::Done { message } => Ok(FlowDone::Done {
            message,
            resume: String::new(),
        }),
        Flow::Conflict { .. } => Ok(FlowDone::Conflict {
            message: text::CONFLICT.to_string(),
        }),
        Flow::Blocked { message } => Ok(FlowDone::Blocked { message }),
    }
}

pub fn do_push(git: &Git, store: &Store, git_ok: bool, id: &str) -> Result<FlowDone, AppError> {
    ensure_git(git_ok)?;
    let (_, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return Ok(stopped());
    }
    match workflow::push_personal(git, &project)? {
        Flow::Done { message } => {
            clear_resume(store, id)?;
            Ok(FlowDone::Done {
                message,
                resume: String::new(),
            })
        }
        Flow::Conflict { .. } => Ok(FlowDone::Conflict {
            message: text::CONFLICT.to_string(),
        }),
        Flow::Blocked { message } => Ok(FlowDone::Blocked { message }),
    }
}

pub fn do_handover(git: &Git, store: &Store, git_ok: bool, id: &str) -> Result<FlowDone, AppError> {
    ensure_git(git_ok)?;
    let (_, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return Ok(stopped());
    }
    match workflow::handover(git, &project)? {
        Flow::Done { message } => {
            clear_resume(store, id)?;
            Ok(FlowDone::Done {
                message,
                resume: String::new(),
            })
        }
        Flow::Conflict { .. } => {
            set_pending(store, id, "handover")?;
            clear_resume(store, id)?;
            Ok(FlowDone::Conflict {
                message: text::CONFLICT.to_string(),
            })
        }
        Flow::Blocked { message } => Ok(FlowDone::Blocked { message }),
    }
}

pub fn do_finish(
    git: &Git,
    store: &Store,
    git_ok: bool,
    id: &str,
    note: &str,
) -> Result<FlowDone, AppError> {
    ensure_git(git_ok)?;
    let (_, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return Err(AppError::new(text::BLOCK_TITLE));
    }
    let pending = configstore::ui_slot(&store.load_ui(), "pending", id);
    workflow::finish_conflict(git, &project, note, chrono::Local::now())?;
    clear_pending(store, id)?;
    let resume = if pending == "pull" || pending == "handover" {
        pending
    } else {
        String::new()
    };
    if resume.is_empty() {
        clear_resume(store, id)?;
    } else {
        set_resume(store, id, &resume)?;
    }
    let message = if resume == "handover" {
        text::RESUME_HAND.to_string()
    } else if resume == "pull" {
        text::RESUME_PULL.to_string()
    } else {
        text::COMMITTED.to_string()
    };
    Ok(FlowDone::Done { message, resume })
}

pub fn do_cancel(git: &Git, store: &Store, git_ok: bool, id: &str) -> Result<FlowDone, AppError> {
    ensure_git(git_ok)?;
    let (_, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return Err(AppError::new(text::BLOCK_TITLE));
    }
    conflict::cancel_merge(git, &project.local)?;
    clear_pending(store, id)?;
    clear_resume(store, id)?;
    Ok(FlowDone::Done {
        message: text::MERGE_CANCELLED.to_string(),
        resume: String::new(),
    })
}

pub fn use_share(
    git: &Git,
    store: &Store,
    git_ok: bool,
    id: &str,
    relative: &str,
) -> Result<ConflictView, AppError> {
    ensure_git(git_ok)?;
    let (saved, project) = load_pair(git, store, id)?;
    if path_blocked(git, &project) {
        return Err(AppError::new(text::BLOCK_TITLE));
    }
    conflict::use_share_version(git, &project.local, relative)?;
    conflict_view(git, &saved, &project)
}

pub fn preview_html(
    git: &Git,
    store: &Store,
    git_ok: bool,
    id: &str,
    preview: &str,
) -> Result<HtmlSource, AppError> {
    ensure_git(git_ok)?;
    if !safe_html_preview(preview) {
        return Err(AppError::new(text::NOT_THIS_TIME));
    }
    let (_, project) = load_pair(git, store, id)?;
    let items = conflict_items(git, &project.local)?;
    let Some(item) = items
        .iter()
        .find(|item| item.html && (item.mine_preview == preview || item.share_preview == preview))
    else {
        return Err(AppError::new(text::NOT_THIS_TIME));
    };
    let bytes =
        fs::read(project.local.join(preview)).map_err(|_| AppError::new(text::NOT_THIS_TIME))?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err(AppError::new(text::LARGE));
    }
    let html = String::from_utf8(bytes).map_err(|_| AppError::new(text::NOT_THIS_TIME))?;
    let directory = project
        .local
        .join(&item.relative)
        .parent()
        .map(path_str)
        .unwrap_or_else(|| path_str(&project.local));
    Ok(HtmlSource { html, directory })
}

pub fn scan_view(git: &Git, store: &Store) -> ScanView {
    collect_scan(git, store, true)
}

fn collect_scan(git: &Git, store: &Store, auto_link: bool) -> ScanView {
    let Ok(cfg) = load_cfg(store) else {
        return ScanView {
            share_root: String::new(),
            notice: text::NOT_THIS_TIME.to_string(),
            suggestions: Vec::new(),
            locals: Vec::new(),
            remotes: Vec::new(),
        };
    };
    let root = cfg.data.share_root.clone().unwrap_or_default();
    if root.is_empty() {
        git.set_share_root(None);
    } else {
        git.set_share_root(Some(root.clone()));
    }
    let appdata = appdata_for(store);
    let added: Vec<PathBuf> = cfg.data.added_folders.iter().map(PathBuf::from).collect();
    let linked: Vec<PathBuf> = cfg
        .data
        .projects
        .iter()
        .map(|item| PathBuf::from(&item.local_path))
        .collect();
    let found = odscan::find_local(&odscan::OdScan {
        appdata: &appdata,
        added: &added,
        linked: &linked,
        canon: git.canon(),
        share_root: &root,
    });
    let mut remote_paths = Vec::new();
    let mut remote_notice = String::new();
    if !root.is_empty() {
        match sharescan::find_projects(git, Path::new(&root)) {
            Ok(paths) => remote_paths = paths,
            Err(err) => remote_notice = err.message,
        }
    }
    let locals_cand: Vec<pairing::LocalCand> = found
        .paths
        .iter()
        .map(|path| pairing::LocalCand {
            path: path_str(path),
            title: pairing::read_title(path),
            name: file_name(path),
            marker_remote: config::read_marker(path).map(|marker| marker.remote_path),
        })
        .collect();
    let remotes_cand: Vec<pairing::RemoteCand> = remote_paths
        .iter()
        .map(|path| pairing::RemoteCand {
            path: path_str(path),
            title: pairing::read_title(path),
            name: file_name(path),
        })
        .collect();
    let existing: Vec<pairing::ExistingPair> = cfg
        .data
        .projects
        .iter()
        .map(|item| pairing::ExistingPair {
            local: item.local_path.clone(),
            remote: item.remote_path.clone(),
        })
        .collect();
    if auto_link && link_unique_titles(git, store, &locals_cand, &remotes_cand) {
        return collect_scan(git, store, false);
    }
    let matched = pairing::suggest(&locals_cand, &remotes_cand, &existing);
    let suggestions: Vec<SuggestionView> = matched
        .suggestions
        .into_iter()
        .map(|item| {
            let project_id = cfg
                .data
                .projects
                .iter()
                .find(|saved| {
                    git.canon().same(&saved.local_path, &item.local)
                        && git.canon().same(&saved.remote_path, &item.remote)
                })
                .map(|saved| saved.project_id.clone())
                .or_else(|| {
                    config::read_marker(Path::new(&item.local)).map(|marker| marker.project_id)
                })
                .unwrap_or_default();
            SuggestionView {
                local_title: title_or_name(&item.local),
                remote_title: title_or_name(&item.remote),
                local_path: item.local,
                remote_path: item.remote,
                reason: item.reason,
                linked: item.linked,
                project_id,
            }
        })
        .collect();
    let locals: Vec<FolderView> = matched
        .unmatched_local
        .into_iter()
        .map(|path| FolderView {
            title: title_or_name(&path),
            path,
        })
        .collect();
    let remotes: Vec<FolderView> = matched
        .unmatched_remote
        .into_iter()
        .map(|path| FolderView {
            title: title_or_name(&path),
            path,
        })
        .collect();
    let notice = if root.is_empty() {
        text::NEED_SHARE_ROOT.to_string()
    } else if !remote_notice.is_empty() {
        remote_notice
    } else if suggestions.is_empty() && locals.is_empty() {
        if found.hint.is_empty() {
            text::NO_AUTO_LOCAL.to_string()
        } else {
            found.hint
        }
    } else {
        String::new()
    };
    ScanView {
        share_root: root,
        notice,
        suggestions,
        locals,
        remotes,
    }
}

fn link_unique_titles(
    git: &Git,
    store: &Store,
    locals: &[pairing::LocalCand],
    remotes: &[pairing::RemoteCand],
) -> bool {
    let pairs = pairing::unique_title_pairs(locals, remotes);
    if pairs.is_empty() {
        return false;
    }
    let Ok(mut cfg) = load_cfg(store) else {
        return false;
    };
    let Some(root) = cfg.data.share_root.clone() else {
        return false;
    };
    if root.is_empty() {
        return false;
    }
    let mut changed = false;
    for (local, remote) in pairs {
        let already = cfg.data.projects.iter().any(|item| {
            git.canon().same(&item.local_path, &local)
                && git.canon().same(&item.remote_path, &remote)
        });
        if already {
            continue;
        }
        if link::confirm(
            git,
            git.canon(),
            &mut cfg,
            Path::new(&local),
            Path::new(&remote),
            &root,
            &account_name(),
            &person_name(),
        )
        .is_ok()
        {
            changed = true;
            if let Ok(reloaded) = load_cfg(store) {
                cfg = reloaded;
            }
        }
    }
    changed
}

pub fn add_local_folder(git: &Git, store: &Store, raw: &str) -> Result<ScanView, AppError> {
    let mut cfg = load_cfg(store)?;
    let root = cfg.data.share_root.clone().unwrap_or_default();
    if root.is_empty() {
        git.set_share_root(None);
    } else {
        git.set_share_root(Some(root.clone()));
    }
    let typed = raw.trim();
    if typed.is_empty() || !Path::new(typed).is_dir() {
        return Err(AppError::new(text::FOLDER_UNREADABLE));
    }
    if inside_root(git, typed, &root) {
        return Err(AppError::new(text::BLOCK_TITLE));
    }
    let canonical = git.canon().remote_url(typed);
    if !cfg
        .data
        .added_folders
        .iter()
        .any(|have| git.canon().same(have, &canonical))
    {
        cfg.data.added_folders.push(canonical);
        cfg.save()?;
    }
    Ok(scan_view(git, store))
}

pub fn link_pair(
    git: &Git,
    store: &Store,
    local_raw: &str,
    remote_raw: &str,
) -> Result<LinkDone, AppError> {
    sync_root(git, store);
    let local = local_raw.trim();
    let remote = remote_raw.trim();
    if local.is_empty() || remote.is_empty() {
        return Err(AppError::new(text::PICK_BOTH));
    }
    let root = git.share_root().unwrap_or_default();
    if root.is_empty() {
        return Err(AppError::new(text::NEED_SHARE_ROOT));
    }
    if git.canon().same(local, remote) || git.canon().is_inside(local, &root) {
        return Ok(LinkDone::Blocked {
            block: block_for_paths(git, store, true, local, remote),
        });
    }
    if !git.canon().is_inside(remote, &root) {
        return Err(AppError::new(text::OUTSIDE_ROOT));
    }
    let mut cfg = load_cfg(store)?;
    if let Some(found) = cfg.data.projects.iter().find(|item| {
        git.canon().same(&item.local_path, local) && git.canon().same(&item.remote_path, remote)
    }) {
        return Ok(LinkDone::Linked {
            project_id: found.project_id.clone(),
        });
    }
    let Some(local_dir) = pathcanon::first_readable_dir(local) else {
        return Err(AppError::new(text::FOLDER_UNREADABLE));
    };
    let Some(remote_dir) = pathcanon::first_readable_dir(remote) else {
        return Err(AppError::new(text::FOLDER_UNREADABLE));
    };
    let linked = link::confirm(
        git,
        git.canon(),
        &mut cfg,
        &local_dir,
        &remote_dir,
        &root,
        &account_name(),
        &person_name(),
    )?;
    Ok(LinkDone::Linked {
        project_id: linked.project_id,
    })
}

pub fn set_share_root(git: &Git, store: &Store, raw: &str) -> Result<(), AppError> {
    let typed = raw.trim();
    let Some(opened) = pathcanon::first_readable_dir(typed) else {
        return Err(AppError::new(text::ROOT_UNREADABLE));
    };
    let mut cfg = load_cfg(store)?;
    let canonical = config::set_share_root(&mut cfg, git.canon(), &opened)?;
    git.set_share_root(Some(canonical));
    Ok(())
}

pub fn diagnostics(git: &Git, project: Option<&Project>, version: &str) -> String {
    let account = account_name();
    let branch = slug::user_branch(&account);
    let mut lines = vec![
        format!("程序版本: {version}"),
        format!("Windows 用户名: {account}"),
        format!("分支: {branch}"),
    ];
    if let Some(project) = project {
        lines.push(format!("本机路径: {}", path_str(&project.local)));
        lines.push(format!("共享路径: {}", path_str(&project.remote)));
        lines.push(format!("主分支名: {}", project.visible_branch));
    } else {
        lines.push("本机路径:".to_string());
        lines.push("共享路径:".to_string());
        lines.push("主分支名:".to_string());
    }
    match git.last() {
        Some(last) => {
            lines.push(format!("最近一次 Git 命令: {}", last.display));
            lines.push(format!("退出码: {}", last.code));
            lines.push("标准错误:".to_string());
            lines.push(last.stderr_tail);
        }
        None => {
            lines.push("最近一次 Git 命令:".to_string());
            lines.push("退出码:".to_string());
            lines.push("标准错误:".to_string());
        }
    }
    lines.join("\n")
}

pub fn diagnostics_for(
    git: &Git,
    store: &Store,
    id: Option<&str>,
    version: &str,
) -> Result<String, AppError> {
    sync_root(git, store);
    let project = if let Some(id) = id {
        if id.is_empty() {
            None
        } else {
            let (_, project) = load_pair(git, store, id)?;
            Some(project)
        }
    } else {
        None
    };
    Ok(diagnostics(git, project.as_ref(), version))
}

pub fn open_path(path: &Path) -> Result<(), AppError> {
    if path.as_os_str().is_empty() || !path.exists() {
        return Err(AppError::new(text::FOLDER_UNREADABLE));
    }
    open_command(path)
        .spawn()
        .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
    Ok(())
}

pub fn launch_opendesign() -> Result<(), AppError> {
    let Some(path) = find_opendesign() else {
        return Err(AppError::new(text::NOT_THIS_TIME));
    };
    Command::new(path)
        .spawn()
        .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
    Ok(())
}

pub fn find_opendesign() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            dirs.push(
                PathBuf::from(local.trim())
                    .join("Programs")
                    .join("Open Design"),
            );
            dirs.push(PathBuf::from(local.trim()).join("Open Design"));
        }
    }
    if let Ok(programs) = std::env::var("PROGRAMFILES") {
        if !programs.trim().is_empty() {
            dirs.push(PathBuf::from(programs.trim()).join("Open Design"));
        }
    }
    if let Ok(programs) = std::env::var("PROGRAMFILES(X86)") {
        if !programs.trim().is_empty() {
            dirs.push(PathBuf::from(programs.trim()).join("Open Design"));
        }
    }
    find_opendesign_in(&dirs)
}

pub fn find_opendesign_in(dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in dirs {
        for name in ["Open Design.exe", "OpenDesign.exe"] {
            let path = dir.join(name);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

pub fn screen_for(signals: &Signals, merging: bool) -> &'static str {
    if signals.path_is_share {
        "block"
    } else if merging {
        "conflict"
    } else {
        "project"
    }
}

pub fn emphasis_for(signals: &Signals) -> &'static str {
    if signals.path_is_share || signals.unreadable || !signals.on_user_branch {
        return "";
    }
    let line = status::sentence(signals);
    if line == text::DIRTY {
        "commit"
    } else if line == text::UNPUSHED {
        "push"
    } else if line == text::PUSHED_NOT_SHARED {
        "handover"
    } else if line == text::REMOTE_NEWER {
        "pull"
    } else {
        ""
    }
}

pub fn account_name() -> String {
    for key in ["USERNAME", "USER"] {
        if let Ok(value) = std::env::var(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    "user".to_string()
}

pub fn person_name() -> String {
    if let Ok(value) = std::env::var("ODGIT_DISPLAY_NAME") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    display_from_system().unwrap_or_else(account_name)
}

fn row_state(git: &Git, git_ok: bool, project: &Project) -> (&'static str, &'static str) {
    if path_blocked(git, project) {
        return (text::ON_SHARE, "block");
    }
    if !git_ok {
        return (text::NO_GIT_BUNDLE, "project");
    }
    let merging = conflict::merge_in_progress(git, &project.local).unwrap_or(false);
    let signals = status::read_signals(
        git,
        &project.local,
        &project.remote,
        &project.share_root,
        &project.user_branch,
        &project.visible_branch,
    );
    (status::sentence(&signals), screen_for(&signals, merging))
}

fn project_view(
    git: &Git,
    store: &Store,
    git_ok: bool,
    saved: &SavedProject,
    project: &Project,
) -> Result<ProjectView, AppError> {
    let resume = configstore::ui_slot(&store.load_ui(), "resume", &saved.project_id);
    if !git_ok {
        let (pull, commit, push, handover) = disabled_actions(text::NO_GIT_BUNDLE);
        return Ok(project_shell(
            saved,
            project,
            text::NO_GIT_BUNDLE,
            "",
            pull,
            commit,
            push,
            handover,
            Vec::new(),
            resume,
        ));
    }
    let signals = status::read_signals(
        git,
        &project.local,
        &project.remote,
        &project.share_root,
        &project.user_branch,
        &project.visible_branch,
    );
    let actions = status::actions(&signals);
    let changes = workflow::list_changes(git, &project.local)
        .unwrap_or_default()
        .into_iter()
        .map(|file| ChangeView {
            path: file.path,
            bytes: file.bytes,
            large: file.large,
            checked_by_default: file.checked_by_default,
        })
        .collect();
    Ok(project_shell(
        saved,
        project,
        status::sentence(&signals),
        emphasis_for(&signals),
        map_action(actions.pull),
        map_action(actions.commit),
        map_action(actions.push),
        map_action(actions.handover),
        changes,
        resume,
    ))
}

fn project_shell(
    saved: &SavedProject,
    project: &Project,
    sentence: &str,
    emphasis: &str,
    pull: ActionView,
    commit: ActionView,
    push: ActionView,
    handover: ActionView,
    changes: Vec<ChangeView>,
    resume: String,
) -> ProjectView {
    let resume_sentence = resume_sentence(&resume);
    ProjectView {
        project_id: saved.project_id.clone(),
        name: saved.name.clone(),
        local_path: path_str(&project.local),
        remote_path: path_str(&project.remote),
        sentence: sentence.to_string(),
        emphasis: emphasis.to_string(),
        pull,
        commit,
        push,
        handover,
        changes,
        resume,
        resume_sentence,
    }
}

fn conflict_view(
    git: &Git,
    saved: &SavedProject,
    project: &Project,
) -> Result<ConflictView, AppError> {
    let items = conflict_items(git, &project.local)?;
    let rels: Vec<String> = items.iter().map(|item| item.relative.clone()).collect();
    let marker_path = first_marker(&project.local, &rels).unwrap_or_default();
    let marker_sentence = if marker_path.is_empty() {
        String::new()
    } else {
        format!("{}：{marker_path}", text::MARKER)
    };
    Ok(ConflictView {
        project_id: saved.project_id.clone(),
        name: saved.name.clone(),
        local_path: path_str(&project.local),
        heading: text::CONFLICT.to_string(),
        items,
        marker_path,
        marker_sentence,
        open_design: find_opendesign().is_some(),
    })
}

fn conflict_items(git: &Git, repo: &Path) -> Result<Vec<ConflictItemView>, AppError> {
    let out = git.ls_unmerged(repo)?;
    if out.code != 0 {
        return Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()));
    }
    let mut grouped: Vec<String> = Vec::new();
    for rec in out.stdout.split(|byte| *byte == 0) {
        if rec.is_empty() {
            continue;
        }
        let rec = String::from_utf8_lossy(rec);
        let Some((meta, path)) = rec.split_once('\t') else {
            continue;
        };
        if path.is_empty() || path.split(['/', '\\']).any(|part| part == "..") {
            continue;
        }
        let mut parts = meta.split_whitespace();
        let _mode = parts.next();
        let _sha = parts.next();
        let stage: u8 = parts.next().unwrap_or("0").parse().unwrap_or(0);
        if stage == 0 || grouped.iter().any(|item| item == path) {
            continue;
        }
        grouped.push(path.to_string());
    }
    grouped.sort();
    let mut items = Vec::new();
    for relative in grouped {
        let mine_preview = conflict::preview_rel(&relative, "我的版本");
        let share_preview = conflict::preview_rel(&relative, "共享版本");
        let mine_path = path_str(&repo.join(&mine_preview));
        let share_path = path_str(&repo.join(&share_preview));
        items.push(ConflictItemView {
            html: is_html_name(&relative),
            using_share: using_share(repo, &relative, &share_preview),
            missing_mine: placeholder(&repo.join(&mine_preview), text::MINE_MISSING_FILE),
            missing_share: placeholder(&repo.join(&share_preview), text::SHARE_MISSING_FILE),
            relative,
            mine_preview,
            share_preview,
            mine_path,
            share_path,
        });
    }
    Ok(items)
}

fn block_for_saved(
    git: &Git,
    store: &Store,
    git_ok: bool,
    saved: &SavedProject,
) -> Result<BlockView, AppError> {
    Ok(block_for_paths(
        git,
        store,
        git_ok,
        &saved.local_path,
        &saved.remote_path,
    ))
}

fn block_for_paths(
    git: &Git,
    store: &Store,
    git_ok: bool,
    blocked: &str,
    remote: &str,
) -> BlockView {
    let root = git.share_root().unwrap_or_default();
    let projects = loaded_projects(git, store);
    let paired = paired_workspace(git, &projects, blocked, remote, &root);
    let extra = share_extra(git, git_ok, Path::new(remote));
    let project_id = projects
        .iter()
        .find(|item| git.canon().same(&item.local_path, blocked))
        .map(|item| item.project_id.clone())
        .unwrap_or_default();
    BlockView {
        title: text::BLOCK_TITLE.to_string(),
        body: text::BLOCK_BODY.to_string(),
        extra,
        action: if paired.is_some() {
            "open-local".to_string()
        } else {
            "scan".to_string()
        },
        local_path: paired.unwrap_or_default(),
        project_id,
    }
}

fn paired_workspace(
    git: &Git,
    projects: &[SavedProject],
    blocked: &str,
    remote: &str,
    root: &str,
) -> Option<String> {
    for project in projects {
        if inside_root(git, &project.local_path, root) {
            continue;
        }
        if git.canon().same(&project.local_path, blocked) {
            continue;
        }
        if git.canon().same(&project.remote_path, blocked)
            || git.canon().same(&project.remote_path, remote)
            || git.canon().same(&project.local_path, remote)
        {
            return Some(project.local_path.clone());
        }
    }
    None
}

fn share_extra(git: &Git, git_ok: bool, remote: &Path) -> Vec<String> {
    if !git_ok || !remote.exists() {
        return Vec::new();
    }
    match git.status(remote) {
        Ok(out) if out.code == 0 && status::porcelain_any(&out.stdout_str()) => {
            vec![text::SHARE_DIRTY.to_string(), text::WONT_TAKE.to_string()]
        }
        _ => Vec::new(),
    }
}

fn prepare_projects(git: &Git, doc: &config::ConfigFile) -> Vec<SavedProject> {
    let mut projects: Vec<SavedProject> = doc
        .projects
        .iter()
        .map(|record| SavedProject {
            project_id: record.project_id.clone(),
            name: String::new(),
            local_path: record.local_path.clone(),
            remote_path: record.remote_path.clone(),
            visible_branch: record.visible_branch.clone(),
            user_branch: record.user_branch.clone(),
            display_name: String::new(),
        })
        .collect();
    for local in &doc.added_folders {
        let Some(marker) = config::read_marker(Path::new(local)) else {
            continue;
        };
        let known = projects.iter().any(|item| {
            item.project_id == marker.project_id || git.canon().same(&item.local_path, local)
        });
        if !known {
            projects.push(SavedProject {
                project_id: marker.project_id,
                name: String::new(),
                local_path: local.clone(),
                remote_path: marker.remote_path,
                visible_branch: marker.visible_branch,
                user_branch: marker.user_branch,
                display_name: String::new(),
            });
        }
    }
    for project in &mut projects {
        if project.user_branch.is_empty() {
            project.user_branch = slug::user_branch(&account_name());
        }
        if project.visible_branch.is_empty() {
            project.visible_branch = "main".to_string();
        }
        if project.display_name.is_empty() {
            project.display_name = person_name();
        }
        if project.name.is_empty() {
            project.name = title_or_name(&project.local_path);
        }
    }
    projects
}

fn to_project(saved: &SavedProject, share_root: &str) -> Project {
    Project {
        local: PathBuf::from(&saved.local_path),
        remote: PathBuf::from(&saved.remote_path),
        share_root: share_root.to_string(),
        visible_branch: saved.visible_branch.clone(),
        user_branch: saved.user_branch.clone(),
        worktree: configstore::local_data_dir()
            .join("worktrees")
            .join(&saved.project_id),
        display_name: saved.display_name.clone(),
        slug: saved
            .user_branch
            .strip_prefix("users/")
            .unwrap_or(&saved.user_branch)
            .to_string(),
    }
}

fn load_pair(git: &Git, store: &Store, id: &str) -> Result<(SavedProject, Project), AppError> {
    sync_root(git, store);
    let saved = loaded_projects(git, store)
        .into_iter()
        .find(|item| item.project_id == id)
        .ok_or_else(|| AppError::new(text::NOT_THIS_TIME))?;
    let root = git.share_root().unwrap_or_default();
    let project = to_project(&saved, &root);
    Ok((saved, project))
}

fn load_cfg(store: &Store) -> Result<config::Store, AppError> {
    config::Store::load(&store.config_path())
}

fn loaded_projects(git: &Git, store: &Store) -> Vec<SavedProject> {
    match load_cfg(store) {
        Ok(cfg) => prepare_projects(git, &cfg.data),
        Err(_) => Vec::new(),
    }
}

fn sync_root(git: &Git, store: &Store) {
    let root = load_cfg(store)
        .ok()
        .and_then(|cfg| cfg.data.share_root)
        .unwrap_or_default();
    if root.is_empty() {
        git.set_share_root(None);
    } else {
        git.set_share_root(Some(root));
    }
}

fn appdata_for(store: &Store) -> PathBuf {
    if let Ok(value) = std::env::var("APPDATA") {
        let appdata = PathBuf::from(value.trim());
        if !value.trim().is_empty() && store.dir.starts_with(&appdata) {
            return appdata;
        }
    }
    store.dir.clone()
}

fn title_or_name(path: &str) -> String {
    pairing::read_title(Path::new(path)).unwrap_or_else(|| file_name(Path::new(path)))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn path_blocked(git: &Git, project: &Project) -> bool {
    guard::blocks(
        git.canon(),
        &path_str(&project.local),
        &project.share_root,
        &[path_str(&project.remote)],
    )
}

fn inside_root(git: &Git, path: &str, root: &str) -> bool {
    !root.is_empty() && (git.canon().is_inside(path, root) || git.canon().same(path, root))
}

fn ensure_git(git_ok: bool) -> Result<(), AppError> {
    if git_ok {
        Ok(())
    } else {
        Err(AppError::new(text::NO_GIT_BUNDLE))
    }
}

fn disabled_actions(reason: &str) -> (ActionView, ActionView, ActionView, ActionView) {
    let action = ActionView {
        enabled: false,
        reason: reason.to_string(),
    };
    (action.clone(), action.clone(), action.clone(), action)
}

fn map_action(state: status::ActionState) -> ActionView {
    ActionView {
        enabled: state.enabled,
        reason: state.reason,
    }
}

fn resume_sentence(kind: &str) -> String {
    if kind == "handover" {
        text::RESUME_HAND.to_string()
    } else if kind == "pull" {
        text::RESUME_PULL.to_string()
    } else {
        String::new()
    }
}

fn set_pending(store: &Store, id: &str, action: &str) -> Result<(), AppError> {
    configstore::set_ui_slot(store, "pending", id, Some(action))
}

fn clear_pending(store: &Store, id: &str) -> Result<(), AppError> {
    configstore::set_ui_slot(store, "pending", id, None)
}

fn set_resume(store: &Store, id: &str, action: &str) -> Result<(), AppError> {
    configstore::set_ui_slot(store, "resume", id, Some(action))
}

fn clear_resume(store: &Store, id: &str) -> Result<(), AppError> {
    configstore::set_ui_slot(store, "resume", id, None)
}

fn stopped() -> FlowDone {
    FlowDone::Blocked {
        message: format!("{}\n{}", text::BLOCK_TITLE, text::BLOCK_BODY),
    }
}

fn using_share(repo: &Path, relative: &str, share_preview: &str) -> bool {
    let working = repo.join(relative);
    let preview = repo.join(share_preview);
    match (fs::read(&working), fs::read(&preview)) {
        (Ok(left), Ok(right)) => left == right,
        (Err(_), Ok(right)) => !working.exists() && right == text::SHARE_MISSING_FILE.as_bytes(),
        _ => false,
    }
}

fn placeholder(path: &Path, marker: &str) -> bool {
    fs::read(path)
        .map(|bytes| bytes == marker.as_bytes())
        .unwrap_or(false)
}

fn first_marker(repo: &Path, rels: &[String]) -> Option<String> {
    for rel in rels {
        let Ok(bytes) = fs::read(repo.join(rel)) else {
            continue;
        };
        if conflict::has_conflict_markers(&bytes) {
            return Some(rel.clone());
        }
    }
    None
}

fn safe_html_preview(path: &str) -> bool {
    (path.starts_with(".od-git-preview/") || path.starts_with(".od-git-preview\\"))
        && !path
            .split(['/', '\\'])
            .any(|part| part == ".." || part.is_empty())
        && is_html_name(path)
}

fn is_html_name(path: &str) -> bool {
    Path::new(path)
        .extension()
        .map(|ext| {
            let ext = ext.to_string_lossy();
            ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm")
        })
        .unwrap_or(false)
}

#[cfg(windows)]
fn open_command(path: &Path) -> Command {
    let mut cmd = Command::new("explorer");
    cmd.arg(path);
    cmd
}

#[cfg(not(windows))]
fn open_command(path: &Path) -> Command {
    let mut cmd = Command::new("xdg-open");
    cmd.arg(path);
    cmd
}

#[cfg(windows)]
fn display_from_system() -> Option<String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "secur32")]
    extern "system" {
        fn GetUserNameExW(format: u32, name: *mut u16, size: *mut u32) -> i32;
    }
    const NAME_DISPLAY: u32 = 3;
    let mut size = 0u32;
    unsafe {
        GetUserNameExW(NAME_DISPLAY, std::ptr::null_mut(), &mut size);
    }
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u16; size as usize];
    let ok = unsafe { GetUserNameExW(NAME_DISPLAY, buf.as_mut_ptr(), &mut size) };
    if ok == 0 {
        return None;
    }
    let text = OsString::from_wide(&buf[..size as usize])
        .to_string_lossy()
        .trim()
        .to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(not(windows))]
fn display_from_system() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn git_at(dir: &Path, root: Option<String>) -> Git {
        Git::new(
            PathBuf::from("/usr/bin/git"),
            dir.join("logs"),
            PathCanon::new(),
            root,
        )
    }

    fn assert_plain(text: &str) {
        let lower = text.to_ascii_lowercase();
        for word in ["commit", "merge", "rebase", "detached"] {
            assert!(!lower.contains(word), "{text}");
        }
    }

    #[test]
    fn every_screen_sentence_and_route() {
        let ready = Signals::blank();
        assert_eq!(status::sentence(&ready), text::READY);
        assert_eq!(screen_for(&ready, false), "project");
        assert_eq!(emphasis_for(&ready), "");
        assert_eq!(
            status::actions(&ready).commit.reason,
            text::NOTHING_TO_COMMIT
        );
        let mut dirty = Signals::blank();
        dirty.dirty = true;
        assert_eq!(status::sentence(&dirty), text::DIRTY);
        assert_eq!(emphasis_for(&dirty), "commit");
        assert_eq!(status::actions(&dirty).pull.reason, text::PULL_FIRST);
        assert_eq!(
            status::actions(&dirty).handover.reason,
            text::COMMIT_FIRST_HAND
        );
        let mut unpushed = Signals::blank();
        unpushed.unpushed = true;
        unpushed.ahead_of_main = 1;
        assert_eq!(status::sentence(&unpushed), text::UNPUSHED);
        assert_eq!(emphasis_for(&unpushed), "push");
        let mut pushed = Signals::blank();
        pushed.ahead_of_main = 2;
        assert_eq!(status::sentence(&pushed), text::PUSHED_NOT_SHARED);
        assert_eq!(emphasis_for(&pushed), "handover");
        let mut newer = Signals::blank();
        newer.main_ahead = 1;
        assert_eq!(status::sentence(&newer), text::REMOTE_NEWER);
        assert_eq!(emphasis_for(&newer), "pull");
        let mut share = Signals::blank();
        share.path_is_share = true;
        share.dirty = true;
        assert_eq!(screen_for(&share, true), "block");
        assert_eq!(status::sentence(&share), text::ON_SHARE);
        assert_eq!(screen_for(&ready, true), "conflict");
        let unread = Signals::unreadable();
        assert_eq!(status::sentence(&unread), text::UNREADABLE);
        assert!(!status::actions(&unread).pull.enabled);
        for line in [
            text::READY,
            text::DIRTY,
            text::UNPUSHED,
            text::PUSHED_NOT_SHARED,
            text::REMOTE_NEWER,
            text::ON_SHARE,
            text::UNREADABLE,
            text::BLOCK_TITLE,
            text::BLOCK_BODY,
            text::WONT_TAKE,
            text::CONFLICT,
            text::PULL_FIRST,
            text::LARGE,
            text::LARGE_HINT,
        ] {
            assert_plain(line);
        }
    }

    #[test]
    fn share_root_is_checked_and_keeps_unknown_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let share = tmp.path().join("nas");
        fs::create_dir(&share).unwrap();
        let store = Store::new(tmp.path().join("cfg"));
        fs::create_dir_all(&store.dir).unwrap();
        let git = git_at(tmp.path(), None);
        fs::write(
            store.config_path(),
            "{\"version\":1,\"custom\":true,\"projects\":[]}\n",
        )
        .unwrap();
        set_share_root(&git, &store, &path_str(&share)).unwrap();
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(store.config_path()).unwrap()).unwrap();
        assert_eq!(saved["shareRoot"], path_str(&share));
        let marker = fs::read_to_string(share.join(".od-git-team.json")).unwrap();
        assert!(marker.contains("\"version\": 1"), "{marker}");
        assert!(configstore::team_root(&marker).is_some());
        set_share_root(&git, &store, &path_str(&share)).unwrap();
        fs::write(
            share.join(".od-git-team.json"),
            "{\"version\":1,\"shareRoot\":\"\\\\\\\\other\\\\root\"}\n",
        )
        .unwrap();
        let err = set_share_root(&git, &store, &path_str(&share)).unwrap_err();
        assert_eq!(err.message, text::ROOT_MISMATCH);
        let missing =
            set_share_root(&git, &store, &path_str(&tmp.path().join("nope"))).unwrap_err();
        assert_eq!(missing.message, text::ROOT_UNREADABLE);
    }

    #[test]
    fn link_refuses_bad_paths_then_connects_a_pair() {
        let tmp = tempfile::tempdir().unwrap();
        let share = tmp.path().join("nas");
        let remote = share.join("brand");
        let local = tmp.path().join("local");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&remote).unwrap();
        fs::create_dir_all(&local).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let store = Store::new(tmp.path().join("cfg"));
        let git = git_at(tmp.path(), None);
        set_share_root(&git, &store, &path_str(&share)).unwrap();
        let blocked = link_pair(&git, &store, &path_str(&remote), &path_str(&remote)).unwrap();
        match blocked {
            LinkDone::Blocked { block } => {
                assert_eq!(block.title, text::BLOCK_TITLE);
                assert_eq!(block.body, text::BLOCK_BODY);
                assert_eq!(block.action, "scan");
                assert_plain(&block.title);
            }
            LinkDone::Linked { .. } => panic!("same path"),
        }
        let err = link_pair(&git, &store, &path_str(&local), &path_str(&outside)).unwrap_err();
        assert_eq!(err.message, text::OUTSIDE_ROOT);
        let err = add_local_folder(&git, &store, &path_str(&remote)).unwrap_err();
        assert_eq!(err.message, text::BLOCK_TITLE);
        let scan = add_local_folder(&git, &store, &path_str(&local)).unwrap();
        assert_eq!(scan.locals.len(), 1);
        assert!(!local.join(".git").exists());
        assert!(!remote.join(".git").exists());
        let again_scan = add_local_folder(&git, &store, &path_str(&local)).unwrap();
        assert_eq!(again_scan.locals.len(), 1);
        fs::write(local.join("index.html"), "<title>品牌站</title>\n").unwrap();
        fs::write(remote.join("index.html"), "<title>品牌站</title>\n").unwrap();
        let linked = link_pair(&git, &store, &path_str(&local), &path_str(&remote)).unwrap();
        let LinkDone::Linked { project_id } = linked else {
            panic!("expected a linked project");
        };
        assert!(!project_id.is_empty());
        assert!(local.join(".git").exists());
        assert!(remote.join(".git").exists());
        let again = link_pair(&git, &store, &path_str(&local), &path_str(&remote)).unwrap();
        let LinkDone::Linked { project_id: second } = again else {
            panic!("expected the same project");
        };
        assert_eq!(second, project_id);
    }

    #[test]
    fn block_page_opens_the_paired_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let share = tmp.path().join("nas");
        let remote = share.join("brand");
        let local = tmp.path().join("workspace");
        fs::create_dir_all(&remote).unwrap();
        fs::create_dir_all(&local).unwrap();
        let store = Store::new(tmp.path().join("cfg"));
        let git = git_at(tmp.path(), Some(path_str(&share)));
        let doc = json!({
            "version": 1,
            "shareRoot": path_str(&share),
            "projects": [
                {
                    "projectId": "bad",
                    "name": "品牌站",
                    "localPath": path_str(&remote),
                    "remotePath": path_str(&remote),
                    "visibleBranch": "main",
                    "userBranch": "users/zhangsan"
                },
                {
                    "projectId": "good",
                    "name": "品牌站",
                    "localPath": path_str(&local),
                    "remotePath": path_str(&remote),
                    "visibleBranch": "main",
                    "userBranch": "users/zhangsan"
                }
            ]
        });
        store.save_config(&doc).unwrap();
        let blocked = block_view(&git, &store, false, "bad").unwrap();
        assert_eq!(blocked.action, "open-local");
        assert_eq!(blocked.local_path, path_str(&local));
        assert!(blocked.extra.is_empty());
        assert_eq!(blocked.title, text::BLOCK_TITLE);
        let home = home_view(&git, &store, false);
        let bad = home
            .projects
            .iter()
            .find(|row| row.project_id == "bad")
            .unwrap();
        assert_eq!(bad.sentence, text::ON_SHARE);
        assert_eq!(bad.screen, "block");
    }

    #[test]
    fn marker_file_returns_a_linked_row_without_writing_git() {
        let tmp = tempfile::tempdir().unwrap();
        let share = tmp.path().join("nas");
        let remote = share.join("brand");
        let local = tmp.path().join("workspace");
        fs::create_dir_all(&remote).unwrap();
        fs::create_dir_all(&local).unwrap();
        fs::write(remote.join("index.html"), "<title>另一处</title>\n").unwrap();
        fs::write(local.join("DESIGN.md"), "# 品牌站\n\n正文\n").unwrap();
        fs::write(
            local.join(".od-git.json"),
            json!({
                "projectId": "from-marker",
                "remotePath": path_str(&remote),
                "visibleBranch": "main",
                "userBranch": "users/zhangsan"
            })
            .to_string(),
        )
        .unwrap();
        let store = Store::new(tmp.path().join("cfg"));
        let git = git_at(tmp.path(), None);
        set_share_root(&git, &store, &path_str(&share)).unwrap();
        add_local_folder(&git, &store, &path_str(&local)).unwrap();
        let scan = scan_view(&git, &store);
        assert_eq!(scan.suggestions.len(), 1);
        assert_eq!(scan.suggestions[0].reason, text::REASON_MARKER);
        assert!(!scan.suggestions[0].linked);
        assert_eq!(scan.suggestions[0].local_title, "品牌站");
        assert!(scan.locals.is_empty());
        assert!(!local.join(".git").exists());
        let home = home_view(&git, &store, false);
        assert_eq!(home.projects[0].project_id, "from-marker");
        assert_eq!(home.projects[0].name, "品牌站");
    }

    #[test]
    fn opendesign_is_found_only_at_known_paths() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(find_opendesign_in(&[tmp.path().join("missing")]).is_none());
        let dir = tmp.path().join("Open Design");
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Open Design.exe");
        fs::write(&exe, b"exe").unwrap();
        assert_eq!(find_opendesign_in(&[dir]), Some(exe));
    }

    #[test]
    fn diagnostics_keep_the_command_and_skip_file_bodies() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        let secret = "SECRET-BODY-SHOULD-NOT-LEAK";
        fs::write(repo.join("page.html"), format!("<p>{secret}</p>")).unwrap();
        let git = git_at(tmp.path(), Some(path_str(&tmp.path().join("share"))));
        let status = git.status(&repo).unwrap();
        assert_ne!(status.code, 0);
        let text = diagnostics(&git, None, "0.1.0");
        assert!(text.contains("程序版本: 0.1.0"), "{text}");
        assert!(text.contains("最近一次 Git 命令:"), "{text}");
        assert!(text.contains("分支: users/"), "{text}");
        assert!(!text.contains(secret), "{text}");
        assert_plain(text::DIAG_COPIED);
    }

    #[test]
    fn view_fields_use_camel_case() {
        let view = HomeView {
            share_root: "root".into(),
            notice: String::new(),
            projects: Vec::new(),
        };
        let value = serde_json::to_value(&view).unwrap();
        assert!(value.get("shareRoot").is_some());
        assert!(value.get("share_root").is_none());
    }

    #[test]
    fn home_and_conflict_follow_the_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let share = tmp.path().join("share-root");
        let remote = share.join("brand");
        let local = tmp.path().join("local");
        fs::create_dir_all(&remote).unwrap();
        fs::create_dir_all(&local).unwrap();
        let git = git_at(tmp.path(), Some(path_str(&share)));
        fs::write(remote.join("page.html"), "<title>共享</title><p>shared</p>").unwrap();
        fs::write(remote.join("logo.png"), b"share-png").unwrap();
        git.bootstrap_share(
            &remote,
            &["page.html".into(), "logo.png".into()],
            text::BOOTSTRAP_MESSAGE,
            "甲",
            "jia@local",
        )
        .unwrap();
        git.config_set(&remote, "receive.denyCurrentBranch", "updateInstead")
            .unwrap();
        git.config_set(&remote, "receive.denyNonFastForwards", "true")
            .unwrap();
        git.init_local(&local).unwrap();
        git.remote_add(&local, &git.canon().remote_url(&path_str(&remote)))
            .unwrap();
        assert_eq!(git.fetch(&local).unwrap().code, 0);
        let sha = git.rev_parse(&local, "origin/main").unwrap().stdout_str();
        let branch = "users/zhangsan";
        assert_eq!(
            git.update_ref(&local, &format!("refs/heads/{branch}"), &sha)
                .unwrap()
                .code,
            0
        );
        assert_eq!(
            git.symbolic_ref(&local, "HEAD", &format!("refs/heads/{branch}"))
                .unwrap()
                .code,
            0
        );
        assert_eq!(git.read_tree(&local, "HEAD").unwrap().code, 0);
        fs::copy(remote.join("page.html"), local.join("page.html")).unwrap();
        fs::copy(remote.join("logo.png"), local.join("logo.png")).unwrap();
        let store = Store::new(tmp.path().join("cfg"));
        store
            .save_config(&json!({
                "version": 1,
                "shareRoot": path_str(&share),
                "projects": [{
                    "projectId": "brand",
                    "name": "品牌站",
                    "localPath": path_str(&local),
                    "remotePath": path_str(&remote),
                    "visibleBranch": "main",
                    "userBranch": branch,
                    "displayName": "张三"
                }]
            }))
            .unwrap();
        let home = home_view(&git, &store, true);
        assert_eq!(home.projects.len(), 1);
        assert_eq!(home.projects[0].sentence, text::READY);
        assert_eq!(home.projects[0].screen, "project");
        assert_plain(&home.projects[0].sentence);
        match open_project(&git, &store, true, "brand").unwrap() {
            Opened::Project { project } => {
                assert!(project.pull.enabled);
                assert!(!project.commit.enabled);
                assert_eq!(project.commit.reason, text::NOTHING_TO_COMMIT);
                assert!(project.changes.is_empty());
            }
            other => panic!("{other:?}"),
        }
        fs::write(local.join("page.html"), "<title>我的</title><p>mine</p>").unwrap();
        let dirty = home_view(&git, &store, true);
        assert_eq!(dirty.projects[0].sentence, text::DIRTY);
        match open_project(&git, &store, true, "brand").unwrap() {
            Opened::Project { project } => {
                assert!(!project.pull.enabled);
                assert_eq!(project.pull.reason, text::PULL_FIRST);
                assert!(project.commit.enabled);
                assert_eq!(project.emphasis, "commit");
                assert!(project.changes.iter().any(|file| file.path == "page.html"));
            }
            other => panic!("{other:?}"),
        }
        git.ensure_identity(&local, "张三", "zhangsan@local")
            .unwrap();
        assert_eq!(git.add(&local, &["page.html".into()]).unwrap().code, 0);
        assert_eq!(git.commit(&local, "mine").unwrap().code, 0);
        fs::write(local.join("logo.png"), b"mine-png").unwrap();
        assert_eq!(git.add(&local, &["logo.png".into()]).unwrap().code, 0);
        assert_eq!(git.commit(&local, "logo").unwrap().code, 0);

        let side = tmp.path().join("side");
        fs::create_dir_all(&side).unwrap();
        git.init_local(&side).unwrap();
        assert_eq!(
            git.remote_add(&side, &git.canon().remote_url(&path_str(&remote)))
                .unwrap()
                .code,
            0
        );
        assert_eq!(git.fetch(&side).unwrap().code, 0);
        let main_sha = git.rev_parse(&side, "origin/main").unwrap().stdout_str();
        assert_eq!(
            git.update_ref(&side, "refs/heads/main", &main_sha)
                .unwrap()
                .code,
            0
        );
        assert_eq!(
            git.symbolic_ref(&side, "HEAD", "refs/heads/main")
                .unwrap()
                .code,
            0
        );
        assert_eq!(git.read_tree(&side, "HEAD").unwrap().code, 0);
        fs::write(
            side.join("page.html"),
            "<title>共享</title><p>shared-v2</p>",
        )
        .unwrap();
        fs::write(side.join("logo.png"), b"share-png-v2").unwrap();
        git.ensure_identity(&side, "乙", "yi@local").unwrap();
        assert_eq!(
            git.add(&side, &["page.html".into(), "logo.png".into()])
                .unwrap()
                .code,
            0
        );
        assert_eq!(git.commit(&side, "side").unwrap().code, 0);
        assert_eq!(git.push(&side, "main", false).unwrap().code, 0);

        let flow = do_pull(&git, &store, true, "brand").unwrap();
        match flow {
            FlowDone::Conflict { message } => assert_eq!(message, text::CONFLICT),
            other => panic!("{other:?}"),
        }
        let opened = open_project(&git, &store, true, "brand").unwrap();
        let Opened::Conflict { conflict } = opened else {
            panic!("{opened:?}");
        };
        assert_eq!(conflict.heading, text::CONFLICT);
        let page = conflict
            .items
            .iter()
            .find(|item| item.relative == "page.html")
            .unwrap();
        assert!(page.html);
        assert!(!page.using_share);
        let logo = conflict
            .items
            .iter()
            .find(|item| item.relative == "logo.png")
            .unwrap();
        assert!(!logo.html);
        let working = fs::read(local.join("page.html")).unwrap();
        assert!(!conflict::has_conflict_markers(&working));
        assert!(working
            .windows(b"<p>mine</p>".len())
            .any(|chunk| chunk == b"<p>mine</p>"));
        let share_preview = fs::read_to_string(local.join(&page.share_preview)).unwrap();
        assert!(share_preview.contains("shared-v2"), "{share_preview}");
        let html = preview_html(&git, &store, true, "brand", &page.mine_preview).unwrap();
        assert!(html.html.contains("<p>mine</p>"));
        assert!(html.directory.contains("local"));
        let rejected = preview_html(&git, &store, true, "brand", &logo.mine_preview).unwrap_err();
        assert_eq!(rejected.message, text::NOT_THIS_TIME);
        let secret = "SECRET-BODY-SHOULD-NOT-LEAK";
        fs::write(local.join("secret.txt"), secret).unwrap();
        let copied = diagnostics_for(&git, &store, Some("brand"), "0.1.0").unwrap();
        assert!(copied.contains("最近一次 Git 命令:"), "{copied}");
        assert!(copied.contains(&path_str(&local)), "{copied}");
        assert!(!copied.contains(secret), "{copied}");
        assert!(!copied.contains("<p>mine</p>"), "{copied}");
        fs::write(local.join("page.html"), "<<<<<<< mine\n").unwrap();
        let marked = match open_project(&git, &store, true, "brand").unwrap() {
            Opened::Conflict { conflict } => conflict,
            other => panic!("{other:?}"),
        };
        assert_eq!(marked.marker_path, "page.html");
        assert_eq!(
            marked.marker_sentence,
            format!("{}：page.html", text::MARKER)
        );
        let err = do_finish(&git, &store, true, "brand", "").unwrap_err();
        assert!(err.message.contains(text::MARKER), "{}", err.message);
        fs::write(local.join("page.html"), "<title>我的</title><p>mine</p>").unwrap();
        let done = do_finish(&git, &store, true, "brand", "").unwrap();
        match done {
            FlowDone::Done { message, resume } => {
                assert_eq!(resume, "pull");
                assert_eq!(message, text::RESUME_PULL);
                assert_plain(&message);
            }
            other => panic!("{other:?}"),
        }
        match open_project(&git, &store, true, "brand").unwrap() {
            Opened::Project { project } => {
                assert_eq!(project.resume, "pull");
                assert_eq!(project.resume_sentence, text::RESUME_PULL);
            }
            other => panic!("{other:?}"),
        }
        fs::write(remote.join("stray.txt"), "direct").unwrap();
        let blocked = block_view(&git, &store, true, "brand").unwrap();
        assert_eq!(blocked.action, "open-local");
        assert_eq!(blocked.local_path, path_str(&local));
        assert_eq!(
            blocked.extra,
            vec![text::SHARE_DIRTY.to_string(), text::WONT_TAKE.to_string()]
        );
        assert_eq!(blocked.title, text::BLOCK_TITLE);
        assert_eq!(blocked.body, text::BLOCK_BODY);
    }
}
