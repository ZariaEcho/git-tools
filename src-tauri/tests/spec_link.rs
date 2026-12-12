use odgit::config::Store;
use odgit::git::Git;
use odgit::odscan::{self, OdScan};
use odgit::pairing::{self, ExistingPair, LocalCand, RemoteCand};
use odgit::pathcanon::{path_str, PathCanon};
use odgit::sharescan;
use odgit::text;
use std::fs;
use std::path::Path;

fn git(root: &Path, share_root: &Path) -> Git {
    Git::new(
        odgit::git::resolve_git(Path::new(env!("CARGO_MANIFEST_DIR")), None).unwrap(),
        root.join("logs"),
        PathCanon::new(),
        Some(path_str(share_root)),
    )
}

#[test]
fn different_titles_fail_then_same_title_passes() {
    let missed = pairing::suggest(
        &[LocalCand {
            path: "/l/abc123".into(),
            title: Some("甲".into()),
            name: "abc123".into(),
            marker_remote: None,
        }],
        &[RemoteCand {
            path: "/r/abc123".into(),
            title: Some("乙".into()),
            name: "abc123".into(),
        }],
        &[],
    );
    eprintln!("fail suggestions {}", missed.suggestions.len());
    assert!(missed.suggestions.is_empty());

    let hit = pairing::suggest(
        &[LocalCand {
            path: "/l/id1".into(),
            title: Some("品牌站".into()),
            name: "id1".into(),
            marker_remote: None,
        }],
        &[RemoteCand {
            path: "/r/brand".into(),
            title: Some(" 品牌站 ".into()),
            name: "brand".into(),
        }],
        &[],
    );
    eprintln!("pass {}", hit.suggestions[0].reason);
    assert_eq!(hit.suggestions[0].reason, text::REASON_TITLE);
}

#[test]
fn scan_does_not_create_git_then_link_keeps_local_file() {
    let tmp = tempfile::tempdir().unwrap();
    let share_root = tmp.path().join("share-root");
    let remote = share_root.join("brand");
    let local = tmp.path().join("local");
    let appdata = tmp.path().join("appdata");
    fs::create_dir_all(remote.join("nested")).unwrap();
    fs::create_dir_all(&local).unwrap();
    fs::write(remote.join("page.html"), "main-version\n").unwrap();
    fs::write(remote.join("DESIGN.md"), "# 品牌站\n").unwrap();
    fs::write(local.join("page.html"), "local-version\n").unwrap();
    fs::write(local.join("DESIGN.md"), "# 品牌站\n").unwrap();
    let projects = appdata
        .join("Open Design")
        .join("namespaces")
        .join("release-stable-win")
        .join("data")
        .join("projects");
    fs::create_dir_all(projects.join("id1")).unwrap();
    fs::write(projects.join("id1").join("DESIGN.md"), "# 品牌站\n").unwrap();
    let inside = share_root.join("not-local");
    fs::create_dir_all(&inside).unwrap();

    let canon = PathCanon::new();
    let git = git(tmp.path(), &share_root);
    let found = sharescan::find_projects(&git, &share_root).unwrap();
    assert!(found.iter().any(|path| path == &remote));
    assert!(!remote.join(".git").exists());
    let locals = odscan::find_local(&OdScan {
        appdata: &appdata,
        added: &[local.clone()],
        linked: &[],
        canon: &canon,
        share_root: &path_str(&share_root),
    });
    assert!(locals.paths.iter().any(|path| path.ends_with("id1")));
    assert!(!locals.paths.iter().any(|path| path == &inside));
    assert!(!local.join(".git").exists());
    eprintln!("fail no-git");

    let mut store = Store::load(&tmp.path().join("config.json")).unwrap();
    let linked = odgit::link::confirm(
        &git,
        &canon,
        &mut store,
        &local,
        &remote,
        &path_str(&share_root),
        "Link",
        "Link",
    )
    .unwrap();
    eprintln!("pass {}", linked.user_branch);
    assert_eq!(
        fs::read_to_string(local.join("page.html")).unwrap(),
        "local-version\n"
    );
    assert!(!remote.join(".od-git.json").exists());
    let status = git.status(&local).unwrap();
    assert_eq!(status.code, 0, "{}", status.stderr_str());
    assert!(
        status.stdout_str().contains("page.html"),
        "{}",
        status.stdout_str()
    );
    assert!(
        !status.stdout_str().contains(".od-git.json"),
        "{}",
        status.stdout_str()
    );
    let log = git.log_bodies(&local, true).unwrap();
    assert!(
        log.stdout_str().contains(text::BOOTSTRAP_MESSAGE),
        "{}",
        log.stdout_str()
    );
    assert!(!log.stdout_str().contains("local-version"));
    assert_eq!(linked.user_branch, "users/link");
    assert!(local.join(".od-git.json").is_file());
}

#[test]
fn link_refuses_the_share_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let share_root = tmp.path().join("share-root");
    let remote = share_root.join("brand");
    fs::create_dir_all(&remote).unwrap();
    fs::write(remote.join("page.html"), "v1\n").unwrap();
    let canon = PathCanon::new();
    let git = git(tmp.path(), &share_root);
    let mut store = Store::load(&tmp.path().join("config.json")).unwrap();
    let err = odgit::link::confirm(
        &git,
        &canon,
        &mut store,
        &remote,
        &remote,
        &path_str(&share_root),
        "Link",
        "Link",
    )
    .unwrap_err();
    eprintln!("fail {}", err.message);
    assert!(err.message.contains("不能在这里改"), "{}", err.message);
    assert!(!remote.join(".git").exists());
}

#[test]
fn other_history_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let share_root = tmp.path().join("share-root");
    let remote = share_root.join("brand");
    let local = tmp.path().join("local");
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir_all(&remote).unwrap();
    fs::create_dir_all(&local).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(remote.join("page.html"), "shared\n").unwrap();
    let canon = PathCanon::new();
    let git = git(tmp.path(), &share_root);
    git.init_local(&local).unwrap();
    fs::write(local.join("own.html"), "mine\n").unwrap();
    git.ensure_identity(&local, "Link", "link@local").unwrap();
    assert_eq!(git.add(&local, &["own.html".into()]).unwrap().code, 0);
    assert_eq!(git.commit(&local, "own history").unwrap().code, 0);
    assert_eq!(
        git.remote_add(&local, &path_str(&elsewhere)).unwrap().code,
        0
    );
    let mut store = Store::load(&tmp.path().join("config.json")).unwrap();
    let err = odgit::link::confirm(
        &git,
        &canon,
        &mut store,
        &local,
        &remote,
        &path_str(&share_root),
        "Link",
        "Link",
    )
    .unwrap_err();
    assert_eq!(err.message, text::OTHER_HISTORY);
    assert!(local.join(".git").is_dir());
    let log = git.log_bodies(&local, true).unwrap();
    assert!(
        log.stdout_str().contains("own history"),
        "{}",
        log.stdout_str()
    );
    let url = git.remote_url(&local).unwrap();
    assert!(
        url.stdout_str().contains("elsewhere"),
        "{}",
        url.stdout_str()
    );
    assert!(!remote.join(".git").exists());
}

#[test]
fn known_share_root_contains_the_trial_and_not_a_local_profile() {
    let canon = PathCanon::new();
    let root = r"\\192.168.0.111\共享磁盘";
    assert!(canon.is_inside(r"\\192.168.0.111\共享磁盘\odgit-试验", root));
    assert!(!canon.is_inside(
        r"C:\Users\Link\AppData\Roaming\Open Design\namespaces\release-stable-win\data\projects\p",
        root
    ));
}

#[test]
fn share_scan_stops_at_depth_and_outside_links() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("share");
    let near = root.join("near");
    let deep = root.join("a").join("b").join("c").join("d").join("e");
    let skipped = root.join("node_modules").join("pkg");
    fs::create_dir_all(&near).unwrap();
    fs::create_dir_all(&deep).unwrap();
    fs::create_dir_all(&skipped).unwrap();
    fs::write(near.join("index.html"), "<title>近</title>").unwrap();
    fs::write(deep.join("index.html"), "<title>深</title>").unwrap();
    fs::write(skipped.join("index.html"), "<title>跳过</title>").unwrap();
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("index.html"), "<title>外</title>").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, root.join("jump")).unwrap();
    let git = git(tmp.path(), &root);
    let found = sharescan::find_projects(&git, &root).unwrap();
    assert!(found.iter().any(|path| path == &near));
    assert!(!found.iter().any(|path| path == &deep));
    assert!(!found.iter().any(|path| path.ends_with("pkg")));
    assert!(!found.iter().any(|path| path.ends_with("jump")));
}

#[test]
fn saved_pair_outranks_a_title() {
    let out = pairing::suggest(
        &[LocalCand {
            path: "/l/id".into(),
            title: Some("甲".into()),
            name: "id".into(),
            marker_remote: None,
        }],
        &[RemoteCand {
            path: "/r/other".into(),
            title: Some("甲".into()),
            name: "other".into(),
        }],
        &[ExistingPair {
            local: "/l/id".into(),
            remote: "/r/other".into(),
        }],
    );
    assert_eq!(out.suggestions.len(), 1);
    assert_eq!(out.suggestions[0].reason, text::REASON_CONFIG);
    assert!(out.suggestions[0].linked);
}

#[test]
fn duplicate_titles_do_not_autolink_then_unique_title_does() {
    let tmp = tempfile::tempdir().unwrap();
    let share = tmp.path().join("share");
    let backup = share.join("不隐-工作区备份-2026-11-22-1116");
    let unique_remote = share.join("唯一项目");
    let shell = share.join("外壳");
    let inner = shell.join("内层");
    let dist = share.join("dist");
    fs::create_dir_all(&backup).unwrap();
    fs::create_dir_all(&unique_remote).unwrap();
    fs::create_dir_all(&inner).unwrap();
    fs::create_dir_all(&dist).unwrap();
    fs::write(backup.join("DESIGN.md"), "# 不隐\n").unwrap();
    fs::write(unique_remote.join("DESIGN.md"), "# 唯一稿\n").unwrap();
    fs::write(shell.join("index.html"), "<title>外壳</title>\n").unwrap();
    fs::write(inner.join("index.html"), "<title>内层</title>\n").unwrap();
    fs::write(dist.join("index.html"), "<title>打包</title>\n").unwrap();
    let locals = tmp.path().join("locals");
    let first = locals.join("甲不隐");
    let second = locals.join("乙不隐");
    let unique_local = locals.join("唯一");
    let dotted = locals.join(".secret");
    let pull = locals.join("job-od-pull-stage");
    let vela = locals.join("vela-stage-old");
    for dir in [&first, &second, &unique_local, &dotted, &pull, &vela] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(first.join("DESIGN.md"), "# 不隐\n").unwrap();
    fs::write(second.join("DESIGN.md"), "# 不隐\n").unwrap();
    fs::write(unique_local.join("DESIGN.md"), "# 唯一稿\n").unwrap();
    fs::write(unique_local.join("page.html"), "keep-local\n").unwrap();
    fs::write(dotted.join("DESIGN.md"), "# 唯一稿\n").unwrap();
    fs::write(pull.join("DESIGN.md"), "# 唯一稿\n").unwrap();
    fs::write(vela.join("DESIGN.md"), "# 唯一稿\n").unwrap();
    let store = odgit::configstore::Store::new(tmp.path().join("cfg"));
    let git = git(tmp.path(), &share);
    odgit::desktop::set_share_root(&git, &store, &path_str(&share)).unwrap();
    let mut saved = odgit::config::Store::load(&store.config_path()).unwrap();
    for dir in [&first, &second, &unique_local, &dotted, &pull, &vela] {
        saved.data.added_folders.push(path_str(dir));
    }
    saved.save().unwrap();
    let scan = odgit::desktop::scan_view(&git, &store);
    let mut listed = Vec::new();
    for item in &scan.locals {
        listed.push(item.path.clone());
    }
    for item in &scan.remotes {
        listed.push(item.path.clone());
    }
    for item in &scan.suggestions {
        listed.push(item.local_path.clone());
        listed.push(item.remote_path.clone());
    }
    let noisy = listed.iter().any(|path| {
        let name = std::path::Path::new(path)
            .file_name()
            .map(|value| value.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        name.starts_with('.')
            || name.contains("od-pull-stage")
            || name.contains("vela-stage")
            || name == "dist"
            || name == "内层"
    });
    let dup_linked = first.join(".git").exists() || second.join(".git").exists();
    eprintln!("fail auto {}", usize::from(dup_linked));
    assert!(!dup_linked);
    assert!(!noisy);
    assert!(unique_local.join(".git").exists());
    assert!(unique_remote.join(".git").exists());
    assert_eq!(
        fs::read_to_string(unique_local.join("page.html")).unwrap(),
        "keep-local\n"
    );
    let local_names = scan
        .locals
        .iter()
        .map(|item| file_name(&item.path))
        .collect::<Vec<_>>();
    assert!(local_names.iter().any(|name| name == "甲不隐"));
    assert!(local_names.iter().any(|name| name == "乙不隐"));
    let remote_names = scan
        .remotes
        .iter()
        .map(|item| file_name(&item.path))
        .collect::<Vec<_>>();
    assert!(remote_names
        .iter()
        .any(|name| name == "不隐-工作区备份-2026-11-22-1116"));
    assert!(scan.suggestions.iter().any(|item| {
        item.linked
            && file_name(&item.local_path) == "唯一"
            && file_name(&item.remote_path) == "唯一项目"
    }));
    eprintln!("pass unique");
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default()
}
