use chrono::TimeZone;
use odgit::conflict::{self, ConflictFile};
use odgit::git::Git;
use odgit::pathcanon::{path_str, PathCanon};
use odgit::slug;
use odgit::status::{self, Signals};
use odgit::text;
use odgit::workflow::{self, Flow, Project};
use std::fs;
use std::path::{Path, PathBuf};

struct World {
    _tmp: tempfile::TempDir,
    git: Git,
    share_root: PathBuf,
    remote: PathBuf,
    local: PathBuf,
    worktree: PathBuf,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let share_root = tmp.path().join("share-root");
    let remote = share_root.join("brand");
    let local = tmp.path().join("local");
    let worktree = tmp.path().join("wt");
    fs::create_dir_all(&remote).unwrap();
    fs::create_dir_all(&local).unwrap();
    let git = Git::new(
        odgit::git::resolve_git(Path::new(env!("CARGO_MANIFEST_DIR")), None).unwrap(),
        tmp.path().join("logs"),
        PathCanon::new(),
        Some(path_str(&share_root)),
    );
    World {
        _tmp: tmp,
        git,
        share_root,
        remote,
        local,
        worktree,
    }
}

fn project(w: &World, username: &str) -> Project {
    let slug = slug::slug(username);
    Project {
        local: w.local.clone(),
        remote: w.remote.clone(),
        share_root: path_str(&w.share_root),
        visible_branch: "main".into(),
        user_branch: format!("users/{slug}"),
        worktree: w.worktree.clone(),
        display_name: username.into(),
        slug,
    }
}

fn write(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
}

fn bootstrap(w: &World, body: &str) {
    write(&w.remote.join("page.html"), body);
    w.git
        .bootstrap_share(
            &w.remote,
            &["page.html".into()],
            text::BOOTSTRAP_MESSAGE,
            "甲",
            "jia@local",
        )
        .unwrap();
    w.git
        .config_set(&w.remote, "receive.denyCurrentBranch", "updateInstead")
        .unwrap();
    w.git
        .config_set(&w.remote, "receive.denyNonFastForwards", "true")
        .unwrap();
}

fn link_local(w: &World, username: &str) {
    let project = project(w, username);
    w.git.init_local(&w.local).unwrap();
    let url = w.git.canon().remote_url(&path_str(&w.remote));
    w.git.remote_add(&w.local, &url).unwrap();
    let fetched = w.git.fetch(&w.local).unwrap();
    assert_eq!(fetched.code, 0, "{}", fetched.stderr_str());
    let sha = w.git.rev_parse(&w.local, "origin/main").unwrap();
    assert_eq!(sha.code, 0, "{}", sha.stderr_str());
    let sha = sha.stdout_str();
    w.git
        .update_ref(
            &w.local,
            &format!("refs/heads/{}", project.user_branch),
            &sha,
        )
        .unwrap();
    w.git
        .symbolic_ref(
            &w.local,
            "HEAD",
            &format!("refs/heads/{}", project.user_branch),
        )
        .unwrap();
    let tree = w.git.read_tree(&w.local, "HEAD").unwrap();
    assert_eq!(tree.code, 0, "{}", tree.stderr_str());
    write(
        &w.local.join("page.html"),
        &fs::read_to_string(w.remote.join("page.html")).unwrap(),
    );
}

fn side_push(w: &World, body: &str, message: &str) {
    let side = w._tmp.path().join("side");
    fs::create_dir_all(&side).unwrap();
    w.git.init_local(&side).unwrap();
    let url = w.git.canon().remote_url(&path_str(&w.remote));
    let added = w.git.remote_add(&side, &url).unwrap();
    assert_eq!(added.code, 0, "{}", added.stderr_str());
    let fetched = w.git.fetch(&side).unwrap();
    assert_eq!(fetched.code, 0, "{}", fetched.stderr_str());
    let sha = w.git.rev_parse(&side, "origin/main").unwrap();
    assert_eq!(sha.code, 0, "{}", sha.stderr_str());
    let sha = sha.stdout_str();
    assert_eq!(
        w.git
            .update_ref(&side, "refs/heads/main", &sha)
            .unwrap()
            .code,
        0
    );
    assert_eq!(
        w.git
            .symbolic_ref(&side, "HEAD", "refs/heads/main")
            .unwrap()
            .code,
        0
    );
    assert_eq!(w.git.read_tree(&side, "HEAD").unwrap().code, 0);
    write(&side.join("page.html"), body);
    w.git.ensure_identity(&side, "side", "side@local").unwrap();
    assert_eq!(w.git.add(&side, &["page.html".into()]).unwrap().code, 0);
    let committed = w.git.commit(&side, message).unwrap();
    assert_eq!(committed.code, 0, "{}", committed.stderr_str());
    let pushed = w.git.push(&side, "main", false).unwrap();
    assert_eq!(pushed.code, 0, "{}", pushed.stderr_str());
}

fn log_text(git: &Git, repo: &Path, latest_only: bool) -> String {
    let out = git.log_bodies(repo, latest_only).unwrap();
    assert_eq!(out.code, 0, "{}", out.stderr_str());
    out.stdout_str()
}

fn now() -> chrono::DateTime<chrono::Local> {
    chrono::Local
        .with_ymd_and_hms(2026, 12, 12, 17, 46, 0)
        .unwrap()
}

fn head(git: &Git, repo: &Path) -> String {
    let out = git.rev_parse(repo, "HEAD").unwrap();
    assert_eq!(out.code, 0, "{}", out.stderr_str());
    out.stdout_str()
}

#[test]
fn personal_push_keeps_share_files_on_main_and_handover_updates_them() {
    let w = world();
    bootstrap(&w, "v1\n");
    link_local(&w, "JiaTest");
    let project = project(&w, "JiaTest");
    write(&w.local.join("page.html"), "v2-personal\n");
    let committed = workflow::commit(&w.git, &project, &["page.html".into()], "", now()).unwrap();
    assert!(matches!(committed, Flow::Done { .. }));
    let log = log_text(&w.git, &w.local, true);
    assert!(log.starts_with("更新 2026-12-12 17:46"), "{log}");
    workflow::push_personal(&w.git, &project).unwrap();
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "v1\n"
    );
    let before = head(&w.git, &w.remote);
    workflow::handover(&w.git, &project).unwrap();
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "v2-personal\n"
    );
    assert_ne!(head(&w.git, &w.remote), before);
    let branch = w.git.current_branch(&w.local).unwrap();
    assert_eq!(branch.stdout_str(), "users/jiatest");
}

#[test]
fn dirty_share_blocks_handover_and_keeps_the_direct_edit() {
    let w = world();
    bootstrap(&w, "v1\n");
    link_local(&w, "JiaTest");
    let project = project(&w, "JiaTest");
    write(&w.local.join("page.html"), "v2\n");
    workflow::commit(&w.git, &project, &["page.html".into()], "", now()).unwrap();
    workflow::push_personal(&w.git, &project).unwrap();
    let main_before = head(&w.git, &w.remote);
    write(&w.remote.join("page.html"), "v1\ndirect\n");
    let result = workflow::handover(&w.git, &project).unwrap();
    match result {
        Flow::Blocked { message } => {
            assert!(message.contains(text::SHARE_DIRTY), "{message}");
            assert!(message.contains("不会覆盖"), "{message}");
        }
        other => panic!("expected block, got {other:?}"),
    }
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "v1\ndirect\n"
    );
    assert_eq!(head(&w.git, &w.remote), main_before);
}

#[test]
fn local_edits_make_pull_and_handover_refuse() {
    let w = world();
    bootstrap(&w, "v1\n");
    link_local(&w, "JiaTest");
    let project = project(&w, "JiaTest");
    write(&w.local.join("page.html"), "dirty\n");
    let pull = workflow::pull(&w.git, &project).unwrap_err();
    assert_eq!(pull.message, text::PULL_FIRST);
    let hand = workflow::handover(&w.git, &project).unwrap_err();
    assert_eq!(hand.message, text::COMMIT_FIRST_HAND);
    assert!(!w.local.join(".git").join("MERGE_HEAD").exists());
    assert_eq!(
        fs::read_to_string(w.local.join("page.html")).unwrap(),
        "dirty\n"
    );
    let signals = status::read_signals(
        &w.git,
        &w.local,
        &w.remote,
        &path_str(&w.share_root),
        &project.user_branch,
        "main",
    );
    assert_eq!(status::sentence(&signals), text::DIRTY);
    let actions = status::actions(&signals);
    assert!(!actions.pull.enabled);
    assert!(!actions.handover.enabled);
}

#[test]
fn conflict_export_has_no_markers_and_markers_reject_the_commit() {
    let w = world();
    bootstrap(&w, "base\n");
    link_local(&w, "JiaTest");
    let project = project(&w, "JiaTest");
    write(&w.local.join("page.html"), "mine\n");
    workflow::commit(&w.git, &project, &["page.html".into()], "", now()).unwrap();
    side_push(&w, "share\n", "share edit");
    let flow = workflow::pull(&w.git, &project).unwrap();
    let Flow::Conflict { files } = flow else {
        panic!("expected conflict, got {flow:?}");
    };
    assert_eq!(files.len(), 1);
    let ConflictFile {
        relative,
        mine_preview,
        share_preview,
        html,
    } = &files[0];
    assert_eq!(relative, "page.html");
    assert!(*html);
    assert_eq!(
        fs::read_to_string(w.local.join(relative)).unwrap(),
        "mine\n"
    );
    assert!(!fs::read_to_string(w.local.join(relative))
        .unwrap()
        .contains("<<<<<<<"));
    assert_eq!(
        fs::read_to_string(w.local.join(mine_preview)).unwrap(),
        "mine\n"
    );
    assert_eq!(
        fs::read_to_string(w.local.join(share_preview)).unwrap(),
        "share\n"
    );
    let exclude = fs::read_to_string(conflict::exclude_path(&w.git, &w.local).unwrap()).unwrap();
    assert!(
        exclude.lines().any(|l| l.trim() == ".od-git-preview"),
        "{exclude}"
    );

    write(&w.local.join("page.html"), "<<<<<<< still here\n");
    let err = workflow::finish_conflict(&w.git, &project, "", now()).unwrap_err();
    assert!(err.message.contains(text::MARKER), "{}", err.message);
    assert!(err.message.contains("page.html"), "{}", err.message);

    write(&w.local.join("page.html"), "mine resolved\n");
    workflow::finish_conflict(&w.git, &project, "改完了", now()).unwrap();
    assert!(!conflict::merge_in_progress(&w.git, &w.local).unwrap());
    let tree = {
        let out = w.git.ls_tree_names(&w.local).unwrap();
        assert_eq!(out.code, 0, "{}", out.stderr_str());
        out.stdout_str()
    };
    assert!(tree.contains("page.html"), "{tree}");
    assert!(!tree.contains(".od-git-preview"), "{tree}");
    assert_eq!(
        fs::read_to_string(w.local.join("page.html")).unwrap(),
        "mine resolved\n"
    );
}

#[test]
fn share_version_keeps_the_index_unmerged() {
    let w = world();
    bootstrap(&w, "base\n");
    link_local(&w, "JiaTest");
    let project = project(&w, "JiaTest");
    write(&w.local.join("page.html"), "mine\n");
    workflow::commit(&w.git, &project, &["page.html".into()], "", now()).unwrap();
    side_push(&w, "share\n", "share edit");
    workflow::pull(&w.git, &project).unwrap();
    conflict::use_share_version(&w.git, &w.local, "page.html").unwrap();
    assert_eq!(
        fs::read_to_string(w.local.join("page.html")).unwrap(),
        "share\n"
    );
    let unmerged = w.git.ls_unmerged(&w.local).unwrap();
    assert!(
        unmerged.stdout_str().contains("page.html"),
        "{}",
        unmerged.stdout_str()
    );
}

#[test]
fn commit_commands_with_dash_c_on_the_share_are_refused() {
    let w = world();
    bootstrap(&w, "v1\n");
    let before = head(&w.git, &w.remote);
    let err = w.git.commit(&w.remote, "nope").unwrap_err();
    assert!(err.message.contains("不能在这里改"), "{}", err.message);
    let err = w.git.add(&w.remote, &["page.html".into()]).unwrap_err();
    assert!(err.message.contains("不能在这里改"), "{}", err.message);
    assert_eq!(head(&w.git, &w.remote), before);
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "v1\n"
    );
}

#[test]
fn status_sentences_follow_the_real_repository() {
    let w = world();
    bootstrap(&w, "v1\n");
    link_local(&w, "JiaTest");
    let project = project(&w, "JiaTest");
    let read = |w: &World, project: &Project| {
        status::read_signals(
            &w.git,
            &project.local,
            &project.remote,
            &project.share_root,
            &project.user_branch,
            &project.visible_branch,
        )
    };
    let ready = read(&w, &project);
    assert_eq!(status::sentence(&ready), text::READY, "{ready:?}");

    write(&w.local.join("page.html"), "v2\n");
    assert_eq!(status::sentence(&read(&w, &project)), text::DIRTY);

    workflow::commit(&w.git, &project, &["page.html".into()], "", now()).unwrap();
    assert_eq!(status::sentence(&read(&w, &project)), text::UNPUSHED);

    workflow::push_personal(&w.git, &project).unwrap();
    assert_eq!(
        status::sentence(&read(&w, &project)),
        text::PUSHED_NOT_SHARED
    );

    side_push(&w, "newer\n", "newer main");
    let newer = read(&w, &project);
    assert!(newer.main_ahead > 0, "{newer:?}");
    assert_eq!(status::sentence(&newer), text::REMOTE_NEWER);

    let on_share = status::read_signals(
        &w.git,
        &w.remote,
        &w.remote,
        &path_str(&w.share_root),
        &project.user_branch,
        "main",
    );
    assert_eq!(status::sentence(&on_share), text::ON_SHARE);

    let mut broken = Signals::blank();
    broken.unreadable = true;
    assert_eq!(status::sentence(&broken), text::UNREADABLE);
}

#[test]
fn two_people_conflict_then_dirty_share_matches_section_13_2() {
    let w = world();
    bootstrap(&w, "MAIN-V1\n");
    link_local(&w, "Jia");
    let jia = project(&w, "Jia");
    write(&w.local.join("page.html"), "JIA-V1\n");
    workflow::commit(&w.git, &jia, &["page.html".into()], "甲的第一版", now()).unwrap();
    workflow::push_personal(&w.git, &jia).unwrap();
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "MAIN-V1\n"
    );

    workflow::handover(&w.git, &jia).unwrap();
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "JIA-V1\n"
    );

    let yi_local = w.local.parent().unwrap().join("yi");
    fs::create_dir_all(&yi_local).unwrap();
    let yi_wt = w.local.parent().unwrap().join("yi-wt");
    let yi_slug = slug::slug("Yi");
    let yi = Project {
        local: yi_local.clone(),
        remote: w.remote.clone(),
        share_root: path_str(&w.share_root),
        visible_branch: "main".into(),
        user_branch: format!("users/{yi_slug}"),
        worktree: yi_wt,
        display_name: "Yi".into(),
        slug: yi_slug,
    };
    w.git.init_local(&yi.local).unwrap();
    w.git
        .remote_add(&yi.local, &w.git.canon().remote_url(&path_str(&w.remote)))
        .unwrap();
    assert_eq!(w.git.fetch(&yi.local).unwrap().code, 0);
    let sha = w
        .git
        .rev_parse(&yi.local, "origin/main")
        .unwrap()
        .stdout_str();
    w.git
        .update_ref(&yi.local, &format!("refs/heads/{}", yi.user_branch), &sha)
        .unwrap();
    w.git
        .symbolic_ref(&yi.local, "HEAD", &format!("refs/heads/{}", yi.user_branch))
        .unwrap();
    assert_eq!(w.git.read_tree(&yi.local, "HEAD").unwrap().code, 0);
    write(&yi.local.join("page.html"), "JIA-V1\n");
    write(&yi.local.join("page.html"), "YI-V1\n");
    workflow::commit(&w.git, &yi, &["page.html".into()], "乙的修改", now()).unwrap();
    workflow::push_personal(&w.git, &yi).unwrap();

    write(&w.local.join("page.html"), "JIA-V2\n");
    workflow::commit(&w.git, &jia, &["page.html".into()], "甲的第二版", now()).unwrap();
    workflow::handover(&w.git, &jia).unwrap();
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "JIA-V2\n"
    );

    let flow = workflow::handover(&w.git, &yi).unwrap();
    let Flow::Conflict { files } = flow else {
        panic!("expected conflict, got {flow:?}");
    };
    assert_eq!(
        fs::read_to_string(yi.local.join(&files[0].relative)).unwrap(),
        "YI-V1\n"
    );
    assert!(!fs::read_to_string(yi.local.join("page.html"))
        .unwrap()
        .contains("<<<<<<<"));
    write(&yi.local.join("page.html"), "YI-RESOLVED\n");
    workflow::finish_conflict(&w.git, &yi, "乙改完", now()).unwrap();
    workflow::handover(&w.git, &yi).unwrap();
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "YI-RESOLVED\n"
    );
    let log = log_text(&w.git, &w.remote, false);
    assert!(log.contains("甲的第二版"), "{log}");

    let main_before = head(&w.git, &w.remote);
    write(&w.remote.join("page.html"), "YI-RESOLVED\nDIRECT\n");
    let blocked = workflow::handover(&w.git, &jia).unwrap();
    assert!(matches!(blocked, Flow::Blocked { .. }));
    assert_eq!(
        fs::read_to_string(w.remote.join("page.html")).unwrap(),
        "YI-RESOLVED\nDIRECT\n"
    );
    assert_eq!(head(&w.git, &w.remote), main_before);
    assert_eq!(
        w.git.current_branch(&w.local).unwrap().stdout_str(),
        jia.user_branch
    );
    assert_eq!(
        w.git.current_branch(&yi.local).unwrap().stdout_str(),
        yi.user_branch
    );
}

#[test]
fn experiment_phases_then_block_direct_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let share = tmp.path().join("share-root").join("trial");
    let home = tmp.path().join("home");
    let bin = odgit::git::resolve_git(Path::new(env!("CARGO_MANIFEST_DIR")), None).unwrap();
    let call = |role: &str, phase: &str, username: &str| {
        odgit::experiment::run(&odgit::experiment::Run {
            git_bin: bin.clone(),
            share: share.clone(),
            home: home.clone(),
            role: role.into(),
            phase: phase.into(),
            username: username.into(),
        })
        .unwrap_or_else(|err| panic!("{role} {phase} {err}"))
    };
    assert!(call("jia", "setup", "Jia").contains("MAIN-V1"));
    assert!(call("yi", "see-old", "Yi").contains("MAIN-V1"));
    assert!(call("jia", "handover", "Jia").contains("JIA-V1"));
    assert!(call("yi", "see-new", "Yi").contains("JIA-V1"));
    assert!(call("yi", "prepare", "Yi").contains("JIA-V1"));
    assert!(call("jia", "second", "Jia").contains("JIA-V2"));
    assert!(call("yi", "conflict", "Yi").contains("甲的提交还在"));
    assert!(call("jia", "direct-edit", "Jia").contains("被拦住"));
}

#[test]
fn experiment_script_does_not_launch_git() {
    let text = include_str!("../../scripts/share-disk-experiment.ps1");
    assert!(text.contains("odgit-experiment"));
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        assert!(!lower.trim_start().starts_with("git "));
        assert!(!lower.contains("& $git"));
    }
}
