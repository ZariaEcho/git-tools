use crate::pathcanon::PathCanon;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardHit {
    pub blocked: bool,
}

pub fn blocks(canon: &PathCanon, path: &str, share_root: &str, share_projects: &[String]) -> bool {
    if share_root.is_empty() && share_projects.is_empty() {
        return false;
    }
    if !share_root.is_empty() && canon.is_inside(path, share_root) {
        return true;
    }
    share_projects
        .iter()
        .any(|project| canon.same(path, project))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_root_and_mapped_project_are_blocked() {
        let c = PathCanon::with_drives([('Z', r"\\nas")]);
        assert!(blocks(
            &c,
            r"Z:\设计\品牌站",
            r"\\nas\设计",
            &[r"\\nas\设计\品牌站".into()]
        ));
        assert!(blocks(&c, r"\\nas\设计", r"\\nas\设计", &[]));
        assert!(!blocks(
            &c,
            r"C:\Users\a\AppData\Roaming\Open Design\namespaces\release\data\projects\p",
            r"\\nas\设计",
            &[r"\\nas\设计\品牌站".into()]
        ));
    }
}
