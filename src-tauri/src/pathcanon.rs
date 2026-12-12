use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct PathCanon {
    drives: HashMap<char, String>,
}

impl PathCanon {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_drives<S, I>(pairs: I) -> Self
    where
        S: AsRef<str>,
        I: IntoIterator<Item = (char, S)>,
    {
        let mut drives = HashMap::new();
        for (letter, target) in pairs {
            let letter = letter.to_ascii_uppercase();
            let key = normalize_unc_or_win(&strip_verbatim(target.as_ref()));
            if !key.is_empty() {
                drives.insert(letter, key.trim_end_matches('\\').to_string());
            }
        }
        Self { drives }
    }

    pub fn system() -> Self {
        Self {
            drives: system_drives(),
        }
    }

    pub fn same(&self, a: &str, b: &str) -> bool {
        let ka = self.key(a);
        let kb = self.key(b);
        !ka.is_empty() && ka == kb
    }

    pub fn is_inside(&self, path: &str, root: &str) -> bool {
        let p = self.key(path);
        let r = self.key(root);
        if p.is_empty() || r.is_empty() {
            return false;
        }
        if p == r {
            return true;
        }
        let sep = if r.starts_with('/') && !r.starts_with("//") {
            "/"
        } else {
            "\\"
        };
        p.starts_with(&(r + sep))
    }

    pub fn remote_url(&self, path: &str) -> String {
        let key = self.key(path);
        if key.starts_with("\\\\") {
            let body = key.trim_start_matches('\\').replace('\\', "/");
            return format!("//{body}");
        }
        key
    }

    pub fn key(&self, raw: &str) -> String {
        let s = raw.trim().trim_matches('"').trim();
        if s.is_empty() {
            return String::new();
        }
        if is_unix_abs(s) {
            return normalize_unix(s);
        }
        let s = strip_verbatim(s);
        if is_unc(&s) {
            return normalize_unc_or_win(&s);
        }
        if let Some(letter) = drive_letter(&s) {
            let rest = components_after_drive(&s);
            if let Some(mapped) = self.drives.get(&letter) {
                return join_win(mapped, &rest);
            }
            return join_win(&format!("{letter}:"), &rest);
        }
        if is_unix_abs(&s) {
            return normalize_unix(&s);
        }
        normalize_unc_or_win(&s)
    }
}

pub fn path_str(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

pub fn directory_spellings(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let push = |out: &mut Vec<String>, value: String| {
        if !value.is_empty() && !out.iter().any(|have| have == &value) {
            out.push(value);
        }
    };
    let text = raw.trim().trim_matches('"');
    push(&mut out, text.to_string());
    if text.starts_with("\\\\") || text.starts_with("//") {
        let body = text.trim_start_matches(['\\', '/']).replace('\\', "/");
        push(&mut out, format!("//{body}"));
        push(&mut out, format!(r"\\{}", body.replace('/', "\\")));
        push(&mut out, format!(r"\\?\UNC\{}", body.replace('/', "\\")));
    }
    out
}

pub fn first_readable_dir(raw: &str) -> Option<PathBuf> {
    for spelling in directory_spellings(raw) {
        if fs::read_dir(&spelling).is_ok() {
            return Some(PathBuf::from(spelling));
        }
    }
    None
}

fn strip_verbatim(s: &str) -> String {
    let t = s.replace('/', "\\");
    if let Some(rest) = t.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = t.strip_prefix(r"\\?\") {
        return rest.to_string();
    }
    if s.starts_with("\\\\") || s.starts_with("//") {
        let body = s.trim_start_matches(['\\', '/']);
        let body = body.replace('/', "\\");
        return format!(r"\\{body}");
    }
    t
}

fn is_unc(s: &str) -> bool {
    s.starts_with("\\\\") || s.starts_with("//")
}

fn is_unix_abs(s: &str) -> bool {
    s.starts_with('/') && !s.starts_with("//")
}

fn drive_letter(s: &str) -> Option<char> {
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        Some((b[0] as char).to_ascii_uppercase())
    } else {
        None
    }
}

fn components_after_drive(s: &str) -> Vec<String> {
    let rest = s.get(2..).unwrap_or("");
    split_win(rest)
}

fn split_win(s: &str) -> Vec<String> {
    s.split(['\\', '/'])
        .filter(|p| !p.is_empty())
        .map(|p| p.to_string())
        .collect()
}

fn join_win(base: &str, parts: &[String]) -> String {
    let mut stack: Vec<String> = split_win(base.trim_end_matches('\\'));
    let unc = base.starts_with("\\\\");
    apply_dots(&mut stack, parts, unc);
    if unc {
        format!(r"\\{}", stack.join("\\"))
    } else if stack.is_empty() {
        String::new()
    } else if stack[0].ends_with(':') {
        if stack.len() == 1 {
            format!("{}\\", stack[0].to_ascii_lowercase())
        } else {
            let mut head = stack[0].to_ascii_lowercase();
            head.push('\\');
            head.push_str(&stack[1..].join("\\"));
            head
        }
    } else {
        stack.join("\\")
    }
}

fn apply_dots(stack: &mut Vec<String>, parts: &[String], unc: bool) {
    let floor = if unc { 2 } else { 1 };
    for part in parts {
        if part == "." {
            continue;
        }
        if part == ".." {
            if stack.len() > floor {
                stack.pop();
            }
            continue;
        }
        stack.push(part.to_ascii_lowercase());
    }
}

fn normalize_unc_or_win(s: &str) -> String {
    if is_unc(s) {
        let body = s.trim_start_matches(['\\', '/']);
        let parts = split_win(body);
        if parts.is_empty() {
            return String::new();
        }
        let mut stack = Vec::new();
        apply_dots(&mut stack, &parts, true);
        if stack.is_empty() {
            return String::new();
        }
        return format!(r"\\{}", stack.join("\\"));
    }
    if drive_letter(s).is_some() {
        let letter = drive_letter(s).unwrap();
        let rest = components_after_drive(s);
        return join_win(&format!("{letter}:"), &rest);
    }
    let parts = split_win(s);
    if parts.is_empty() {
        return String::new();
    }
    let mut stack = Vec::new();
    for part in &parts {
        if part == "." {
            continue;
        }
        if part == ".." {
            stack.pop();
            continue;
        }
        stack.push(part.to_ascii_lowercase());
    }
    stack.join("\\")
}

fn normalize_unix(s: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    for part in s.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            stack.pop();
            continue;
        }
        stack.push(part);
    }
    format!("/{}", stack.join("/"))
}

#[cfg(windows)]
fn system_drives() -> HashMap<char, String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDriveStringsW(len: u32, buf: *mut u16) -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    #[link(name = "mpr")]
    extern "system" {
        fn WNetGetConnectionW(local: *const u16, remote: *mut u16, len: *mut u32) -> u32;
    }
    const DRIVE_REMOTE: u32 = 4;
    const NO_ERROR: u32 = 0;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    fn from_wide(buf: &[u16]) -> String {
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..end])
            .to_string_lossy()
            .to_string()
    }

    let mut raw = vec![0u16; 512];
    let n = unsafe { GetLogicalDriveStringsW(raw.len() as u32, raw.as_mut_ptr()) };
    if n == 0 || n as usize >= raw.len() {
        return HashMap::new();
    }
    raw.truncate(n as usize);
    let mut drives = HashMap::new();
    for drive in raw.split(|c| *c == 0).filter(|d| !d.is_empty()) {
        let label = from_wide(drive);
        let mut root = wide(&label);
        let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
        if kind != DRIVE_REMOTE {
            continue;
        }
        let letter = label.chars().next().map(|c| c.to_ascii_uppercase());
        let Some(letter) = letter else { continue };
        let local = wide(&format!("{letter}:"));
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let rc = unsafe { WNetGetConnectionW(local.as_ptr(), buf.as_mut_ptr(), &mut len) };
        if rc != NO_ERROR {
            continue;
        }
        let unc = from_wide(&buf);
        let key = normalize_unc_or_win(&strip_verbatim(&unc));
        if !key.is_empty() {
            drives.insert(letter, key.trim_end_matches('\\').to_string());
        }
        let _ = root;
    }
    drives
}

#[cfg(not(windows))]
fn system_drives() -> HashMap<char, String> {
    HashMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nas() -> PathCanon {
        PathCanon::with_drives([('Z', r"\\nas")])
    }

    #[test]
    fn mapped_drive_matches_unc() {
        let c = nas();
        assert!(c.same(r"Z:\设计\品牌站", r"\\nas\设计\品牌站"));
        assert!(c.same(r"z:/设计/品牌站", r"\\NAS\设计\品牌站"));
        assert!(c.same(r"\\nas\设计\品牌站", r"//nas/设计/品牌站"));
        assert!(c.is_inside(r"Z:\设计\品牌站", r"\\nas\设计"));
        assert!(!c.is_inside(r"Z:\设计师", r"\\nas\设计"));
        assert!(!c.is_inside(r"C:\Users\a", r"\\nas\设计"));
    }

    #[test]
    fn dots_and_trailing_slash() {
        let c = nas();
        assert!(c.same(r"\\nas\设计\品牌站\", r"\\nas\设计\品牌站"));
        assert!(c.same(r"\\nas\设计\.\品牌站", r"\\nas\设计\品牌站"));
        assert!(c.same(r"\\?\UNC\nas\设计\品牌站", r"\\nas\设计\品牌站"));
    }

    #[test]
    fn share_unc_contains_the_backup_folder() {
        let c = PathCanon::new();
        let root = r"\\192.168.0.111\共享磁盘";
        let remote = r"\\192.168.0.111\共享磁盘\不隐-工作区备份-2026-11-22-1116";
        assert!(c.is_inside(remote, root));
        assert_eq!(
            c.remote_url(remote),
            "//192.168.0.111/共享磁盘/不隐-工作区备份-2026-11-22-1116"
        );
        let spells = directory_spellings(root);
        assert!(spells
            .iter()
            .any(|item| item == r"\\192.168.0.111\共享磁盘"));
        assert!(spells.iter().any(|item| item == "//192.168.0.111/共享磁盘"));
        assert!(spells
            .iter()
            .any(|item| item == r"\\?\UNC\192.168.0.111\共享磁盘"));
        assert!(c.same(
            r"//192.168.0.111/共享磁盘/不隐-工作区备份-2026-11-22-1116",
            remote
        ));
        assert!(c.same(
            r"\\?\UNC\192.168.0.111\共享磁盘\不隐-工作区备份-2026-11-22-1116",
            remote
        ));
        assert!(c.is_inside(
            r"\\?\UNC\192.168.0.111\共享磁盘\不隐-工作区备份-2026-11-22-1116",
            r"//192.168.0.111/共享磁盘/"
        ));
        assert!(!c.key(root).is_empty());
    }

    #[test]
    fn unix_paths_stay_unix() {
        let c = PathCanon::new();
        assert!(c.same("/tmp/share/品牌站", "/tmp/share/品牌站"));
        assert!(c.is_inside("/tmp/share/品牌站", "/tmp/share"));
        assert!(!c.is_inside("/tmp/share2/品牌站", "/tmp/share"));
        assert!(!c.is_inside("/tmp/share", "/tmp/share/品牌站"));
    }
}
