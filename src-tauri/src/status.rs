use crate::git::Git;
use crate::guard;
use crate::pathcanon::path_str;
use crate::text;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signals {
    pub path_is_share: bool,
    pub unreadable: bool,
    pub on_user_branch: bool,
    pub dirty: bool,
    pub main_ahead: u64,
    pub ahead_of_main: u64,
    pub unpushed: bool,
    pub share_dirty: bool,
}

impl Signals {
    pub fn blank() -> Self {
        Self {
            path_is_share: false,
            unreadable: false,
            on_user_branch: true,
            dirty: false,
            main_ahead: 0,
            ahead_of_main: 0,
            unpushed: false,
            share_dirty: false,
        }
    }

    pub fn unreadable() -> Self {
        Self {
            unreadable: true,
            on_user_branch: false,
            ..Self::blank()
        }
    }
}

pub fn read_signals(
    git: &Git,
    local: &Path,
    remote: &Path,
    share_root: &str,
    user_branch: &str,
    visible: &str,
) -> Signals {
    if guard::blocks(
        git.canon(),
        &path_str(local),
        share_root,
        &[path_str(remote)],
    ) {
        let mut s = Signals::blank();
        s.path_is_share = true;
        return s;
    }
    let status = match git.status(local) {
        Ok(out) if out.code == 0 => out,
        _ => return Signals::unreadable(),
    };
    let branch = match git.current_branch(local) {
        Ok(out) if out.code == 0 => out.stdout_str(),
        _ => return Signals::unreadable(),
    };
    if branch != user_branch {
        let mut s = Signals::blank();
        s.on_user_branch = false;
        s.dirty = porcelain_dirty(&status.stdout_str());
        return s;
    }
    if git.fetch(local).map(|o| o.code == 0).unwrap_or(false) == false {
        return Signals::unreadable();
    }
    let counts = match git.rev_list_left_right(local, &format!("origin/{visible}...HEAD")) {
        Ok(out) if out.code == 0 => out.stdout_str(),
        _ => return Signals::unreadable(),
    };
    let Some((main_ahead, ahead_of_main)) = parse_pair(&counts) else {
        return Signals::unreadable();
    };
    let unpushed = match unpushed_commits(git, local, user_branch, visible) {
        Some(v) => v,
        None => return Signals::unreadable(),
    };
    let share = match git.status(remote) {
        Ok(out) if out.code == 0 => out.stdout_str(),
        _ => return Signals::unreadable(),
    };
    Signals {
        path_is_share: false,
        unreadable: false,
        on_user_branch: true,
        dirty: porcelain_dirty(&status.stdout_str()),
        main_ahead,
        ahead_of_main,
        unpushed,
        share_dirty: porcelain_any(&share),
    }
}

fn unpushed_commits(git: &Git, local: &Path, user_branch: &str, visible: &str) -> Option<bool> {
    let remote_ref = format!("origin/{user_branch}");
    let has = git.rev_parse(local, &remote_ref).ok()?;
    let range = if has.code == 0 {
        format!("origin/{user_branch}..HEAD")
    } else {
        format!("origin/{visible}..HEAD")
    };
    let out = git.rev_list_count(local, &range).ok()?;
    if out.code != 0 {
        return None;
    }
    out.stdout_str().parse::<u64>().ok().map(|n| n > 0)
}

fn parse_pair(text: &str) -> Option<(u64, u64)> {
    let mut parts = text.split_whitespace();
    let left = parts.next()?.parse().ok()?;
    let right = parts.next()?.parse().ok()?;
    Some((left, right))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionState {
    pub enabled: bool,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Actions {
    pub pull: ActionState,
    pub commit: ActionState,
    pub push: ActionState,
    pub handover: ActionState,
    pub handover_opens_block: bool,
}

pub fn sentence(s: &Signals) -> &'static str {
    if s.path_is_share {
        return text::ON_SHARE;
    }
    if s.unreadable {
        return text::UNREADABLE;
    }
    if !s.on_user_branch {
        return text::WRONG_BRANCH;
    }
    if s.dirty {
        return text::DIRTY;
    }
    if s.main_ahead > 0 {
        return text::REMOTE_NEWER;
    }
    if s.unpushed {
        return text::UNPUSHED;
    }
    if s.ahead_of_main > 0 {
        return text::PUSHED_NOT_SHARED;
    }
    text::READY
}

pub fn actions(s: &Signals) -> Actions {
    let off = |reason: &str| ActionState {
        enabled: false,
        reason: reason.to_string(),
    };
    let on = ActionState {
        enabled: true,
        reason: String::new(),
    };
    if s.path_is_share {
        let a = off(text::ON_SHARE);
        return Actions {
            pull: a.clone(),
            commit: a.clone(),
            push: a.clone(),
            handover: a,
            handover_opens_block: false,
        };
    }
    if s.unreadable {
        let a = off(text::UNREADABLE);
        return Actions {
            pull: a.clone(),
            commit: a.clone(),
            push: a.clone(),
            handover: a,
            handover_opens_block: false,
        };
    }
    if !s.on_user_branch {
        let a = off(text::WRONG_BRANCH);
        return Actions {
            pull: a.clone(),
            commit: a.clone(),
            push: a.clone(),
            handover: a,
            handover_opens_block: false,
        };
    }
    let pull = if s.dirty {
        off(text::PULL_FIRST)
    } else {
        on.clone()
    };
    let commit = if s.dirty {
        on.clone()
    } else {
        off(text::NOTHING_TO_COMMIT)
    };
    let push = on.clone();
    let (handover, handover_opens_block) = if s.dirty {
        (off(text::COMMIT_FIRST_HAND), false)
    } else if s.share_dirty {
        (on.clone(), true)
    } else {
        (on, false)
    };
    Actions {
        pull,
        commit,
        push,
        handover,
        handover_opens_block,
    }
}

pub fn ignored_status_path(path: &str) -> bool {
    let path = path.trim().trim_matches('"');
    let path = path.strip_prefix("./").unwrap_or(path);
    fn hit(path: &str, name: &str) -> bool {
        path == name
            || path.starts_with(&format!("{name}/"))
            || path.starts_with(&format!("{name}\\"))
    }
    hit(path, ".od-git-preview") || hit(path, "node_modules") || path == ".od-git.json"
}

pub fn porcelain_paths(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.len() < 4 {
            continue;
        }
        let rest = &line[3..];
        let path = if let Some((_, dest)) = rest.split_once(" -> ") {
            dest
        } else {
            rest
        };
        out.push(path.trim().trim_matches('"').to_string());
    }
    out
}

pub fn porcelain_dirty(text: &str) -> bool {
    porcelain_paths(text)
        .into_iter()
        .any(|p| !ignored_status_path(&p))
}

pub fn porcelain_any(text: &str) -> bool {
    porcelain_paths(text).iter().any(|p| !p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean() -> Signals {
        Signals {
            path_is_share: false,
            unreadable: false,
            on_user_branch: true,
            dirty: false,
            main_ahead: 0,
            ahead_of_main: 0,
            unpushed: false,
            share_dirty: false,
        }
    }

    #[test]
    fn every_home_sentence() {
        assert_eq!(sentence(&clean()), text::READY);
        let mut s = clean();
        s.dirty = true;
        assert_eq!(sentence(&s), text::DIRTY);
        s = clean();
        s.unpushed = true;
        s.ahead_of_main = 1;
        assert_eq!(sentence(&s), text::UNPUSHED);
        s = clean();
        s.ahead_of_main = 2;
        assert_eq!(sentence(&s), text::PUSHED_NOT_SHARED);
        s = clean();
        s.main_ahead = 1;
        assert_eq!(sentence(&s), text::REMOTE_NEWER);
        s = clean();
        s.path_is_share = true;
        s.dirty = true;
        assert_eq!(sentence(&s), text::ON_SHARE);
        s = clean();
        s.unreadable = true;
        s.dirty = true;
        assert_eq!(sentence(&s), text::UNREADABLE);
    }

    #[test]
    fn pull_and_handover_need_a_clean_worktree() {
        let mut s = clean();
        s.dirty = true;
        let a = actions(&s);
        assert!(!a.pull.enabled);
        assert_eq!(a.pull.reason, text::PULL_FIRST);
        assert!(!a.handover.enabled);
        assert_eq!(a.handover.reason, text::COMMIT_FIRST_HAND);
        assert!(a.commit.enabled);
    }

    #[test]
    fn preview_files_do_not_count_as_dirty() {
        let text = "?? .od-git-preview/a.html.我的版本.html\n";
        assert!(!porcelain_dirty(text));
        assert!(porcelain_dirty(
            " M index.html\n?? .od-git-preview/a.html\n"
        ));
    }
}
