use crate::error::AppError;
use crate::git::{Git, GitOutput};
use crate::guard;
use crate::pathcanon::{path_str, PathCanon};
use crate::slug;
use crate::text;
use crate::workflow::{self, Flow, Project};
use chrono::Local;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Run {
    pub git_bin: PathBuf,
    pub share: PathBuf,
    pub home: PathBuf,
    pub role: String,
    pub phase: String,
    pub username: String,
}

pub fn default_home() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("OdGit").join("experiment");
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".local")
        .join("share")
        .join("OdGit")
        .join("experiment")
}

pub fn default_username() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "user".into())
}

pub fn run(opts: &Run) -> Result<String, AppError> {
    require_role(&opts.role, &opts.phase)?;
    let (git, project) = open(opts)?;
    match opts.phase.as_str() {
        "setup" => setup(&git, &project),
        "see-old" => expect_page(&project, "MAIN-V1\n", "共享文件仍是 MAIN-V1"),
        "handover" => hand(&git, &project, "JIA-V1\n", "共享文件已是 JIA-V1"),
        "see-new" => expect_page(&project, "JIA-V1\n", "共享文件已是 JIA-V1"),
        "prepare" => prepare(&git, &project),
        "second" => second(&git, &project),
        "conflict" => conflict(&git, &project),
        "direct-edit" => direct_edit(&git, &project),
        _ => Err(AppError::new("没有这个阶段")),
    }
}

fn require_role(role: &str, phase: &str) -> Result<(), AppError> {
    let jia = matches!(phase, "setup" | "handover" | "second" | "direct-edit");
    let yi = matches!(phase, "see-old" | "see-new" | "prepare" | "conflict");
    if jia && role != "jia" {
        return Err(AppError::new("这个阶段要在电脑甲上跑"));
    }
    if yi && role != "yi" {
        return Err(AppError::new("这个阶段要在电脑乙上跑"));
    }
    if !jia && !yi {
        return Err(AppError::new("没有这个阶段"));
    }
    Ok(())
}

fn open(opts: &Run) -> Result<(Git, Project), AppError> {
    let share_root = opts
        .share
        .parent()
        .ok_or_else(|| AppError::new(text::OUTSIDE_ROOT))?;
    let git = Git::new(
        opts.git_bin.clone(),
        opts.home.join("logs"),
        PathCanon::system(),
        Some(path_str(share_root)),
    );
    let slug = slug::slug(&opts.username);
    let project = Project {
        local: opts.home.join(&opts.role),
        remote: opts.share.clone(),
        share_root: path_str(share_root),
        visible_branch: "main".into(),
        user_branch: format!("users/{slug}"),
        worktree: opts.home.join("worktrees").join(&opts.role),
        display_name: opts.username.clone(),
        slug,
    };
    Ok((git, project))
}

fn setup(git: &Git, project: &Project) -> Result<String, AppError> {
    if project.remote.join(".git").exists() {
        return Err(AppError::new(
            "这个文件夹里已经有仓库，换一个空的试验目录。",
        ));
    }
    write_file(&project.remote.join("page.html"), "MAIN-V1\n")?;
    git.bootstrap_share(
        &project.remote,
        &["page.html".into()],
        text::BOOTSTRAP_MESSAGE,
        &project.display_name,
        &format!("{}@local", project.slug),
    )?;
    must(git.config_set(
        &project.remote,
        "receive.denyCurrentBranch",
        "updateInstead",
    )?)?;
    must(git.config_set(&project.remote, "receive.denyNonFastForwards", "true")?)?;
    attach(git, project)?;
    write_file(&project.local.join("page.html"), "JIA-V1\n")?;
    flow_ok(workflow::commit(
        git,
        project,
        &["page.html".into()],
        "甲的第一版",
        Local::now(),
    )?)?;
    flow_ok(workflow::push_personal(git, project)?)?;
    expect_page(project, "MAIN-V1\n", "个人分支已推送，共享文件仍是 MAIN-V1")
}

fn prepare(git: &Git, project: &Project) -> Result<String, AppError> {
    attach(git, project)?;
    write_file(&project.local.join("page.html"), "YI-V1\n")?;
    flow_ok(workflow::commit(
        git,
        project,
        &["page.html".into()],
        "乙的修改",
        Local::now(),
    )?)?;
    flow_ok(workflow::push_personal(git, project)?)?;
    expect_page(
        project,
        "JIA-V1\n",
        "乙的个人分支已推送，共享文件仍是 JIA-V1",
    )
}

fn second(git: &Git, project: &Project) -> Result<String, AppError> {
    write_file(&project.local.join("page.html"), "JIA-V2\n")?;
    flow_ok(workflow::commit(
        git,
        project,
        &["page.html".into()],
        "甲的第二版",
        Local::now(),
    )?)?;
    hand(git, project, "JIA-V2\n", "共享文件已是 JIA-V2")
}

fn hand(git: &Git, project: &Project, body: &str, ok: &str) -> Result<String, AppError> {
    flow_ok(workflow::handover(git, project)?)?;
    expect_page(project, body, ok)
}

fn conflict(git: &Git, project: &Project) -> Result<String, AppError> {
    match workflow::handover(git, project)? {
        Flow::Conflict { .. } => {}
        Flow::Blocked { message } => return Err(AppError::new(message)),
        Flow::Done { .. } => return Err(AppError::new("程序应该停在冲突")),
    }
    let page = read_page(&project.local)?;
    if !page.contains("YI-V1") || has_marker(&page) {
        return Err(AppError::new("正式文件不是我的版本"));
    }
    write_file(&project.local.join("page.html"), "YI-RESOLVED\n")?;
    workflow::finish_conflict(git, project, "乙改完", Local::now())?;
    flow_ok(workflow::handover(git, project)?)?;
    expect_page(project, "YI-RESOLVED\n", "")?;
    let log = git.log_bodies(&project.remote, false)?;
    if log.code != 0 || !log.stdout_str().contains("甲的第二版") {
        return Err(AppError::new("甲的提交不见了"));
    }
    Ok("共享文件已是 YI-RESOLVED，甲的提交还在".into())
}

fn direct_edit(git: &Git, project: &Project) -> Result<String, AppError> {
    let before = must_text(git.rev_parse(&project.remote, "HEAD")?)?;
    let current = read_page(&project.remote)?;
    write_file(
        &project.remote.join("page.html"),
        &format!("{}\nDIRECT\n", current.trim_end_matches(['\r', '\n'])),
    )?;
    match workflow::handover(git, project)? {
        Flow::Blocked { message } if message.contains("直接修改") => {}
        Flow::Blocked { message } => return Err(AppError::new(message)),
        _ => return Err(AppError::new("交给大家应该被拦住")),
    }
    let after = must_text(git.rev_parse(&project.remote, "HEAD")?)?;
    if before != after {
        return Err(AppError::new("共享历史被改动了"));
    }
    let page = read_page(&project.remote)?;
    if !page.contains("DIRECT") {
        return Err(AppError::new("直接修改不见了"));
    }
    Ok("直接修改还在，交给大家被拦住".into())
}

fn attach(git: &Git, project: &Project) -> Result<(), AppError> {
    if guard::blocks(
        git.canon(),
        &path_str(&project.local),
        &project.share_root,
        &[path_str(&project.remote)],
    ) {
        return Err(AppError::new(format!(
            "{}\n{}",
            text::BLOCK_TITLE,
            text::BLOCK_BODY
        )));
    }
    if project.local.join(".git").exists() {
        return Err(AppError::new(
            "本机试验目录里已经有仓库，删掉试验目录后再试。",
        ));
    }
    fs::create_dir_all(&project.local)
        .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
    must(git.init_local(&project.local)?)?;
    let url = git.canon().remote_url(&path_str(&project.remote));
    must(git.remote_add(&project.local, &url)?)?;
    must(git.fetch(&project.local)?)?;
    let sha = must_text(git.rev_parse(&project.local, "origin/main")?)?;
    must(git.update_ref(
        &project.local,
        &format!("refs/heads/{}", project.user_branch),
        &sha,
    )?)?;
    must(git.symbolic_ref(
        &project.local,
        "HEAD",
        &format!("refs/heads/{}", project.user_branch),
    )?)?;
    must(git.read_tree(&project.local, "HEAD")?)?;
    let body = read_page(&project.remote)?;
    write_file(&project.local.join("page.html"), &body)
}

fn expect_page(project: &Project, body: &str, ok: &str) -> Result<String, AppError> {
    let got = read_page(&project.remote)?;
    if trim_end(&got) != trim_end(body) {
        return Err(AppError::new(format!("共享文件是 {got}，期望 {body}")));
    }
    Ok(ok.to_string())
}

fn read_page(dir: &Path) -> Result<String, AppError> {
    fs::read_to_string(dir.join("page.html"))
        .map_err(|err| AppError::with_detail(text::UNREADABLE, err.to_string()))
}

fn write_file(path: &Path, body: &str) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
    }
    fs::write(path, body).map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))
}

fn must(out: GitOutput) -> Result<(), AppError> {
    if out.code == 0 {
        Ok(())
    } else {
        Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()))
    }
}

fn must_text(out: GitOutput) -> Result<String, AppError> {
    if out.code != 0 {
        return Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()));
    }
    Ok(out.stdout_str())
}

fn flow_ok(flow: Flow) -> Result<(), AppError> {
    match flow {
        Flow::Done { .. } => Ok(()),
        Flow::Blocked { message } => Err(AppError::new(message)),
        Flow::Conflict { .. } => Err(AppError::new(text::CONFLICT)),
    }
}

fn trim_end(text: &str) -> &str {
    text.trim_end_matches(['\r', '\n'])
}

fn has_marker(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim();
        trimmed.starts_with("<<<<<<<") || trimmed.starts_with(">>>>>>>") || trimmed == "======="
    })
}
