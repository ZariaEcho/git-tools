use crate::error::AppError;
use crate::pathcanon::{path_str, PathCanon};
use crate::text;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct LastGit {
    pub display: String,
    pub code: i32,
    pub stderr_tail: String,
}

#[derive(Clone, Copy)]
enum Policy {
    Read,
    Mutate,
}

pub struct Git {
    bin: PathBuf,
    log_dir: PathBuf,
    empty_config: PathBuf,
    canon: PathCanon,
    share_root: Mutex<Option<String>>,
    timeout: Duration,
    last: Mutex<Option<LastGit>>,
    assume_foreign_owner: AtomicBool,
    explicit_safe: AtomicBool,
}

impl Git {
    pub fn new(
        bin: PathBuf,
        log_dir: PathBuf,
        canon: PathCanon,
        share_root: Option<String>,
    ) -> Self {
        let _ = fs::create_dir_all(&log_dir);
        let empty_config = log_dir.join("no-global-gitconfig");
        let _ = fs::write(&empty_config, b"");
        Self {
            bin,
            log_dir,
            empty_config,
            canon,
            share_root: Mutex::new(share_root),
            timeout: Duration::from_secs(180),
            last: Mutex::new(None),
            assume_foreign_owner: AtomicBool::new(false),
            explicit_safe: AtomicBool::new(true),
        }
    }

    #[cfg(test)]
    fn set_assume_foreign_owner(&self, yes: bool) {
        self.assume_foreign_owner.store(yes, Ordering::Relaxed);
    }

    #[cfg(test)]
    fn set_explicit_safe(&self, yes: bool) {
        self.explicit_safe.store(yes, Ordering::Relaxed);
    }

    pub fn set_share_root(&self, root: Option<String>) {
        *lock(&self.share_root) = root;
    }

    pub fn share_root(&self) -> Option<String> {
        lock(&self.share_root).clone()
    }

    pub fn last(&self) -> Option<LastGit> {
        lock(&self.last).clone()
    }

    pub fn status(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(repo, &["status", "--porcelain", "-uall"], Policy::Read)
    }

    pub fn canon(&self) -> &PathCanon {
        &self.canon
    }

    pub fn ensure_identity(&self, repo: &Path, name: &str, email: &str) -> Result<(), AppError> {
        if self.config_get(repo, "user.name")?.is_none() {
            let out = self.config_set(repo, "user.name", name)?;
            if out.code != 0 {
                return Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()));
            }
        }
        if self.config_get(repo, "user.email")?.is_none() {
            let out = self.config_set(repo, "user.email", email)?;
            if out.code != 0 {
                return Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()));
            }
        }
        Ok(())
    }

    pub fn fetch(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(repo, &["fetch", "origin"], Policy::Read)
    }

    pub fn rev_parse(&self, repo: &Path, rev: &str) -> Result<GitOutput, AppError> {
        check_rev(rev)?;
        self.run(
            repo,
            &["rev-parse", "--verify", "--quiet", rev],
            Policy::Read,
        )
    }

    pub fn current_branch(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(repo, &["rev-parse", "--abbrev-ref", "HEAD"], Policy::Read)
    }

    pub fn is_bare(&self, repo: &Path) -> Result<bool, AppError> {
        let out = self.run(repo, &["rev-parse", "--is-bare-repository"], Policy::Read)?;
        if out.code != 0 {
            return Ok(false);
        }
        Ok(out.stdout_str().eq_ignore_ascii_case("true"))
    }

    pub fn rev_list_left_right(&self, repo: &Path, range: &str) -> Result<GitOutput, AppError> {
        check_rev(range)?;
        self.run(
            repo,
            &["rev-list", "--left-right", "--count", range],
            Policy::Read,
        )
    }

    pub fn rev_list_count(&self, repo: &Path, range: &str) -> Result<GitOutput, AppError> {
        check_rev(range)?;
        self.run(repo, &["rev-list", "--count", range], Policy::Read)
    }

    pub fn merge_base_ancestor(
        &self,
        repo: &Path,
        ancestor: &str,
        descendant: &str,
    ) -> Result<GitOutput, AppError> {
        check_rev(ancestor)?;
        check_rev(descendant)?;
        self.run(
            repo,
            &["merge-base", "--is-ancestor", ancestor, descendant],
            Policy::Read,
        )
    }

    pub fn merge_base(&self, repo: &Path, left: &str, right: &str) -> Result<GitOutput, AppError> {
        check_rev(left)?;
        check_rev(right)?;
        self.run(repo, &["merge-base", left, right], Policy::Read)
    }

    pub fn git_path(&self, repo: &Path, name: &str) -> Result<PathBuf, AppError> {
        if name.contains("..") || name.starts_with('-') {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        let out = self.run(repo, &["rev-parse", "--git-path", name], Policy::Read)?;
        if out.code != 0 {
            return Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()));
        }
        Ok(abs_from_repo(repo, &out.stdout_str()))
    }

    pub fn config_get(&self, repo: &Path, key: &str) -> Result<Option<String>, AppError> {
        check_config_key(key)?;
        let out = self.run(repo, &["config", "--local", "--get", key], Policy::Read)?;
        if out.code != 0 {
            return Ok(None);
        }
        let v = out.stdout_str();
        if v.is_empty() {
            Ok(None)
        } else {
            Ok(Some(v))
        }
    }

    pub fn config_set(&self, repo: &Path, key: &str, value: &str) -> Result<GitOutput, AppError> {
        check_config_key(key)?;
        if value.chars().any(|c| c == '\n' || c == '\0') {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        self.run(repo, &["config", "--local", key, value], Policy::Read)
    }

    pub fn ls_unmerged(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(repo, &["ls-files", "-u", "-z"], Policy::Read)
    }

    pub fn cat_blob(&self, repo: &Path, sha: &str) -> Result<Vec<u8>, AppError> {
        if !is_sha(sha) {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        let out = self.run(repo, &["cat-file", "blob", sha], Policy::Read)?;
        if out.code != 0 {
            return Err(AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str()));
        }
        Ok(out.stdout)
    }

    pub fn init_local(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(repo, &["init"], Policy::Mutate)
    }

    pub fn remote_add(&self, repo: &Path, url: &str) -> Result<GitOutput, AppError> {
        if url.contains('\n') || url.starts_with('-') {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        self.run(repo, &["remote", "add", "origin", url], Policy::Mutate)
    }

    pub fn remote_url(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(repo, &["remote", "get-url", "origin"], Policy::Read)
    }

    pub fn update_ref(&self, repo: &Path, name: &str, sha: &str) -> Result<GitOutput, AppError> {
        check_rev(name)?;
        if !is_sha(sha) {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        self.run(repo, &["update-ref", name, sha], Policy::Mutate)
    }

    pub fn symbolic_ref(
        &self,
        repo: &Path,
        name: &str,
        target: &str,
    ) -> Result<GitOutput, AppError> {
        check_rev(name)?;
        check_rev(target)?;
        self.run(repo, &["symbolic-ref", name, target], Policy::Mutate)
    }

    pub fn read_tree(&self, repo: &Path, tree: &str) -> Result<GitOutput, AppError> {
        check_rev(tree)?;
        self.run(repo, &["read-tree", tree], Policy::Mutate)
    }

    pub fn add(&self, repo: &Path, paths: &[String]) -> Result<GitOutput, AppError> {
        if paths.is_empty() {
            return Ok(GitOutput::empty());
        }
        for p in paths {
            check_pathspec(p)?;
        }
        let mut args = vec!["add", "--"];
        let owned: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
        args.extend(owned.iter().copied());
        self.run(repo, &args, Policy::Mutate)
    }

    pub fn commit(&self, repo: &Path, message: &str) -> Result<GitOutput, AppError> {
        if message.contains('\0') {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        self.run(repo, &["commit", "-m", message], Policy::Mutate)
    }

    pub fn merge(&self, repo: &Path, rev: &str) -> Result<GitOutput, AppError> {
        check_rev(rev)?;
        self.run(repo, &["merge", "--no-edit", rev], Policy::Mutate)
    }

    pub fn merge_ff_only(&self, repo: &Path, rev: &str) -> Result<GitOutput, AppError> {
        check_rev(rev)?;
        self.run(repo, &["merge", "--ff-only", rev], Policy::Mutate)
    }

    pub fn merge_abort(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(repo, &["merge", "--abort"], Policy::Mutate)
    }

    pub fn reset_merge(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(repo, &["reset", "--merge"], Policy::Mutate)
    }

    pub fn push(
        &self,
        repo: &Path,
        branch: &str,
        set_upstream: bool,
    ) -> Result<GitOutput, AppError> {
        check_rev(branch)?;
        if set_upstream {
            self.run(repo, &["push", "-u", "origin", branch], Policy::Mutate)
        } else {
            self.run(repo, &["push", "origin", branch], Policy::Mutate)
        }
    }

    pub fn log_bodies(&self, repo: &Path, latest_only: bool) -> Result<GitOutput, AppError> {
        if latest_only {
            self.run(repo, &["log", "-1", "--format=%B"], Policy::Read)
        } else {
            self.run(repo, &["log", "--format=%B"], Policy::Read)
        }
    }

    pub fn ls_tree_names(&self, repo: &Path) -> Result<GitOutput, AppError> {
        self.run(
            repo,
            &["ls-tree", "-r", "--name-only", "HEAD"],
            Policy::Read,
        )
    }

    pub fn worktree_add(
        &self,
        repo: &Path,
        path: &Path,
        branch: &str,
    ) -> Result<GitOutput, AppError> {
        check_rev(branch)?;
        let path = path_str(path);
        if path.starts_with('-') {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        self.run(repo, &["worktree", "add", &path, branch], Policy::Mutate)
    }

    pub fn worktree_remove(&self, repo: &Path, path: &Path) -> Result<GitOutput, AppError> {
        let path = path_str(path);
        self.run(repo, &["worktree", "remove", &path], Policy::Mutate)
    }

    pub fn bootstrap_share(
        &self,
        repo: &Path,
        paths: &[String],
        message: &str,
        name: &str,
        email: &str,
    ) -> Result<(), AppError> {
        if message != text::BOOTSTRAP_MESSAGE {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        let head = self.run_raw(repo, &["rev-parse", "--verify", "--quiet", "HEAD"])?;
        if head.code == 0 {
            return Err(AppError::new(text::NOT_THIS_TIME));
        }
        let init = self.run_raw(repo, &["init", "-b", "main"])?;
        if init.code != 0 && !repo.join(".git").exists() {
            return Err(AppError::with_detail(
                text::NOT_THIS_TIME,
                init.stderr_str(),
            ));
        }
        self.ensure_identity(repo, name, email)?;
        if paths.is_empty() {
            let commit = self.run_raw(repo, &["commit", "--allow-empty", "-m", message])?;
            if commit.code != 0 {
                return Err(AppError::with_detail(
                    text::NOT_THIS_TIME,
                    commit.stderr_str(),
                ));
            }
            return Ok(());
        }
        for p in paths {
            check_pathspec(p)?;
        }
        let mut args = vec!["add".to_string(), "--".to_string()];
        args.extend(paths.iter().cloned());
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let add = self.run_raw(repo, &arg_refs)?;
        if add.code != 0 {
            return Err(AppError::with_detail(text::NOT_THIS_TIME, add.stderr_str()));
        }
        let commit = self.run_raw(repo, &["commit", "-m", message])?;
        if commit.code != 0 {
            return Err(AppError::with_detail(
                text::NOT_THIS_TIME,
                commit.stderr_str(),
            ));
        }
        Ok(())
    }

    pub fn inside_share(&self, repo: &Path) -> bool {
        let root = lock(&self.share_root).clone();
        let Some(root) = root else {
            return false;
        };
        self.canon.is_inside(&path_str(repo), &root)
    }

    fn run(&self, repo: &Path, args: &[&str], policy: Policy) -> Result<GitOutput, AppError> {
        if matches!(policy, Policy::Mutate) {
            let root = lock(&self.share_root).clone();
            if root.is_none() {
                return Err(AppError::new(text::NEED_SHARE_ROOT));
            }
            if self.inside_share(repo) {
                return Err(AppError::new(text::BLOCK_TITLE));
            }
        }
        reject_dangerous(args)?;
        self.execute(repo, args, true)
    }

    fn run_raw(&self, repo: &Path, args: &[&str]) -> Result<GitOutput, AppError> {
        self.execute(repo, args, true)
    }

    fn execute(
        &self,
        repo: &Path,
        args: &[&str],
        protect_remote: bool,
    ) -> Result<GitOutput, AppError> {
        reject_dangerous(args)?;
        if protect_remote && spawns_remote_transport(args) {
            self.install_transport_safe(repo)?;
        }
        self.spawn(repo, args)
    }

    fn install_transport_safe(&self, repo: &Path) -> Result<(), AppError> {
        if !repo.join(".git").exists() {
            return Ok(());
        }
        let origin = self.execute(repo, &["remote", "get-url", "origin"], false)?;
        let remote = if origin.code == 0 {
            Some(origin.stdout_str())
        } else {
            None
        };
        let receive = self.transport_program("receive-pack", remote.as_deref());
        let upload = self.transport_program("upload-pack", remote.as_deref());
        for (key, value) in [
            ("remote.origin.receivepack", receive.as_str()),
            ("remote.origin.uploadpack", upload.as_str()),
        ] {
            let out = self.execute(repo, &["config", "--local", key, value], false)?;
            if out.code != 0 {
                return Err(share_git_error(repo, &out));
            }
        }
        Ok(())
    }

    fn transport_program(&self, service: &str, remote: Option<&str>) -> String {
        let bin = path_str(&self.bin).replace('\\', "/");
        let mut cmd = format!("\"{bin}\"");
        for arg in self.safe_directory_args(remote.map(Path::new).unwrap_or(Path::new("."))) {
            cmd.push_str(" -c ");
            cmd.push_str(&shell_quote(&arg));
        }
        cmd.push(' ');
        cmd.push_str(service);
        cmd
    }

    fn safe_directory_args(&self, repo: &Path) -> Vec<String> {
        let mut values = vec!["*".to_string()];
        if self.explicit_safe.load(Ordering::Relaxed) {
            values.extend(explicit_safe_values(repo));
        }
        values
            .into_iter()
            .map(|value| format!("safe.directory={value}"))
            .collect()
    }

    fn spawn(&self, repo: &Path, args: &[&str]) -> Result<GitOutput, AppError> {
        let workdir = git_workdir(repo);
        let display = format!("git -C {} {}", path_str(&workdir), args.join(" "));
        let mut cmd = Command::new(&self.bin);
        for arg in self.safe_directory_args(&workdir) {
            cmd.arg("-c").arg(arg);
        }
        cmd.arg("-c")
            .arg("commit.gpgsign=false")
            .arg("-c")
            .arg("core.autocrlf=false")
            .arg("-c")
            .arg("core.quotepath=false")
            .arg("-c")
            .arg("core.fsmonitor=false")
            .arg("-C")
            .arg(&workdir)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "Never")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &self.empty_config)
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "safe.directory")
            .env("GIT_CONFIG_VALUE_0", "*")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE");
        if self.assume_foreign_owner.load(Ordering::Relaxed) {
            cmd.env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::with_detail(text::NO_GIT_BUNDLE, format!("{display}: {e}")))?;
        let mut stdout_pipe = child.stdout.take().unwrap();
        let mut stderr_pipe = child.stderr.take().unwrap();
        let out_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout_pipe.read_to_end(&mut buf);
            buf
        });
        let err_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr_pipe.read_to_end(&mut buf);
            buf
        });

        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() > self.timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err(AppError::new(text::UNREADABLE));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                Err(e) => {
                    return Err(AppError::with_detail(text::NOT_THIS_TIME, e.to_string()));
                }
            }
        };
        let stdout = out_thread.join().unwrap_or_default();
        let stderr = err_thread.join().unwrap_or_default();
        let code = status.code().unwrap_or(1);
        let stderr_text = String::from_utf8_lossy(&stderr).to_string();
        let tail = tail_lines(&stderr_text, 50);
        *lock(&self.last) = Some(LastGit {
            display: display.clone(),
            code,
            stderr_tail: tail.clone(),
        });
        self.write_log(&display, code, &tail);
        Ok(GitOutput {
            code,
            stdout,
            stderr,
        })
    }

    fn write_log(&self, display: &str, code: i32, stderr_tail: &str) {
        let _ = fs::create_dir_all(&self.log_dir);
        let day = chrono::Local::now().format("%Y-%m-%d").to_string();
        let path = self.log_dir.join(format!("{day}.log"));
        let line = format!(
            "[{}] {}\nexit={code}\nstderr:\n{stderr_tail}\n",
            chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"),
            display
        );
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
            use std::io::Write;
            let _ = file.write_all(line.as_bytes());
        }
    }
}

#[derive(Debug)]
pub struct GitOutput {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl GitOutput {
    fn empty() -> Self {
        Self {
            code: 0,
            stdout: Vec::new(),
            stderr: Vec::new(),
        }
    }

    pub fn stdout_str(&self) -> String {
        String::from_utf8_lossy(&self.stdout)
            .trim_end_matches(['\r', '\n'])
            .to_string()
    }

    pub fn stderr_str(&self) -> String {
        String::from_utf8_lossy(&self.stderr).to_string()
    }
}

fn git_workdir(repo: &Path) -> PathBuf {
    let text = path_str(repo);
    if text.starts_with("\\\\") || text.starts_with("//") {
        let body = text.trim_start_matches(['\\', '/']).replace('\\', "/");
        return PathBuf::from(format!("//{body}"));
    }
    repo.to_path_buf()
}

fn explicit_safe_values(repo: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let work = path_str(&git_workdir(repo));
    if !work.is_empty() && work != "." {
        out.push(work.clone());
        if work.starts_with("//") {
            out.push(format!("%(prefix)/{work}"));
        }
    }
    let original = path_str(repo).replace('\\', "/");
    if !original.is_empty() && original != work && !out.iter().any(|have| have == &original) {
        out.push(original);
    }
    out
}

fn shell_quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        if ch == '\\' || ch == '"' || ch == '$' || ch == '`' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

pub fn ownership_blocked(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("dubious ownership")
        || lower.contains("unsafe repository")
        || lower.contains("non-local directory")
        || lower.contains("safe.directory")
}

fn path_spell_blocked(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("not a git repository")
        || lower.contains("no such file or directory")
        || lower.contains("cannot change to")
        || lower.contains("unable to access")
}

pub fn share_git_error(repo: &Path, out: &GitOutput) -> AppError {
    let reachable = fs::read_dir(repo).is_ok()
        || crate::pathcanon::first_readable_dir(&path_str(repo)).is_some();
    if reachable && (ownership_blocked(&out.stderr_str()) || path_spell_blocked(&out.stderr_str()))
    {
        return AppError::with_detail(text::NOT_THIS_TIME, out.stderr_str());
    }
    AppError::new(text::UNREADABLE)
}

pub fn resolve_bundled_git(exe: &Path, resource_dir: Option<&Path>) -> Result<PathBuf, AppError> {
    first_file(&bundled_candidates(exe, resource_dir))
}

pub fn resolve_git(exe: &Path, resource_dir: Option<&Path>) -> Result<PathBuf, AppError> {
    let mut candidates = bundled_candidates(exe, resource_dir);
    candidates.extend(platform_candidates());
    first_file(&candidates)
}

pub(crate) fn resolve_program_git(
    exe: &Path,
    resource_dir: Option<&Path>,
) -> Result<PathBuf, AppError> {
    let path = resolve_git(exe, resource_dir)?;
    if is_mingit_exe(&path) {
        Ok(path)
    } else {
        Err(AppError::new(text::NO_GIT_BUNDLE))
    }
}

fn is_mingit_exe(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == "git.exe")
        && path.components().any(|part| part.as_os_str() == "mingit")
}

fn bundled_candidates(exe: &Path, resource_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = exe.parent() {
        candidates.push(dir.join("mingit").join("cmd").join("git.exe"));
        candidates.push(
            dir.join("resources")
                .join("mingit")
                .join("cmd")
                .join("git.exe"),
        );
    }
    if let Some(dir) = resource_dir {
        candidates.push(dir.join("mingit").join("cmd").join("git.exe"));
        candidates.push(dir.join("cmd").join("git.exe"));
        candidates.push(
            dir.join("resources")
                .join("mingit")
                .join("cmd")
                .join("git.exe"),
        );
    }
    candidates
}

fn platform_candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let mut paths = Vec::new();
        for key in ["ProgramFiles", "ProgramFiles(x86)"] {
            let Ok(root) = std::env::var(key) else {
                continue;
            };
            let root = PathBuf::from(root);
            paths.push(root.join("Git").join("cmd").join("git.exe"));
            paths.push(root.join("Git").join("bin").join("git.exe"));
        }
        paths
    } else {
        vec![
            PathBuf::from("/usr/bin/git"),
            PathBuf::from("/usr/local/bin/git"),
        ]
    }
}

fn first_file(candidates: &[PathBuf]) -> Result<PathBuf, AppError> {
    for path in candidates {
        if path.is_file() {
            return Ok(path.clone());
        }
    }
    Err(AppError::new(text::NO_GIT_BUNDLE))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn spawns_remote_transport(args: &[&str]) -> bool {
    matches!(
        args.first().copied(),
        Some("fetch") | Some("push") | Some("ls-remote") | Some("pull")
    )
}

fn reject_dangerous(args: &[&str]) -> Result<(), AppError> {
    for a in args {
        if *a == "--force"
            || *a == "--force-with-lease"
            || *a == "-f"
            || *a == "--hard"
            || *a == "--mirror"
            || *a == "+refs/*"
        {
            return Err(AppError::new("程序不会强制覆盖共享磁盘上的历史。"));
        }
    }
    Ok(())
}

fn check_rev(rev: &str) -> Result<(), AppError> {
    if is_safe_rev(rev) || is_range(rev) {
        Ok(())
    } else {
        Err(AppError::new(text::NOT_THIS_TIME))
    }
}

fn is_safe_rev(rev: &str) -> bool {
    !rev.is_empty()
        && !rev.starts_with('-')
        && !rev.contains("..")
        && !rev.contains('@')
        && !rev.contains('\\')
        && !rev.contains(' ')
        && rev
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
}

fn is_range(rev: &str) -> bool {
    let body = rev.replace("...", "\u{0}").replace("..", "\u{0}");
    body.split('\u{0}').all(|part| {
        !part.is_empty()
            && !part.starts_with('-')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
    }) && (rev.contains("...") || rev.contains(".."))
}

fn check_pathspec(path: &str) -> Result<(), AppError> {
    if path.is_empty()
        || path.starts_with('-')
        || path.starts_with('/')
        || path.starts_with('\\')
        || path.contains('\0')
        || path.split(['/', '\\']).any(|p| p == "..")
    {
        return Err(AppError::new(text::NOT_THIS_TIME));
    }
    Ok(())
}

fn check_config_key(key: &str) -> Result<(), AppError> {
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    {
        return Err(AppError::new(text::NOT_THIS_TIME));
    }
    Ok(())
}

fn is_sha(sha: &str) -> bool {
    (sha.len() == 40 || sha.len() == 64) && sha.bytes().all(|b| b.is_ascii_hexdigit())
}

fn abs_from_repo(repo: &Path, printed: &str) -> PathBuf {
    let p = PathBuf::from(printed.trim());
    if p.is_absolute() {
        p
    } else {
        repo.join(p)
    }
}

pub fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn windows_git_exe_missing_fails_then_bundled_file_passes() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("OdGit.exe");
        fs::write(&exe, b"").unwrap();
        let git_exe = dir.path().join("mingit").join("cmd").join("git.exe");
        let err = first_file(std::slice::from_ref(&git_exe)).unwrap_err();
        eprintln!("fail {}", err.message);
        assert_eq!(err.message, text::NO_GIT_BUNDLE);
        fs::create_dir_all(git_exe.parent().unwrap()).unwrap();
        fs::write(&git_exe, b"x").unwrap();
        let found = resolve_git(&exe, None).unwrap();
        eprintln!("pass {}", found.display());
        assert_eq!(found, git_exe);
        assert!(found.ends_with(Path::new("mingit").join("cmd").join("git.exe")));
    }

    #[test]
    fn bundled_git_is_not_taken_from_a_random_directory() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("设计同步.exe");
        fs::write(&exe, b"").unwrap();
        let err = resolve_bundled_git(&exe, None).unwrap_err();
        assert_eq!(err.message, text::NO_GIT_BUNDLE);
    }

    #[test]
    fn bundled_git_beside_the_executable() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("设计同步.exe");
        fs::write(&exe, b"").unwrap();
        let git = dir.path().join("mingit").join("cmd").join("git.exe");
        fs::create_dir_all(git.parent().unwrap()).unwrap();
        fs::write(&git, b"x").unwrap();
        let found = resolve_bundled_git(&exe, None).unwrap();
        assert_eq!(found, git);
    }

    #[test]
    fn program_git_uses_mingit_beside_the_program_and_skips_other_gits() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("设计同步.exe");
        fs::write(&exe, b"").unwrap();
        let err = resolve_program_git(&exe, None).unwrap_err();
        assert_eq!(err.message, text::NO_GIT_BUNDLE);
        let git = dir.path().join("mingit").join("cmd").join("git.exe");
        fs::create_dir_all(git.parent().unwrap()).unwrap();
        fs::write(&git, b"x").unwrap();
        assert_eq!(resolve_program_git(&exe, None).unwrap(), git);
    }

    #[test]
    fn git_lookup_lists_files_and_not_a_path_search() {
        let exe = Path::new(r"C:\Users\me\AppData\Local\设计同步\设计同步.exe");
        let resource = Path::new(r"C:\Users\me\AppData\Local\设计同步");
        let bundled = bundled_candidates(exe, Some(resource));
        assert!(!bundled.is_empty());
        for path in bundled {
            assert!(path.components().count() > 1);
            assert_eq!(
                path.file_name().and_then(|name| name.to_str()),
                Some("git.exe")
            );
        }
        for path in platform_candidates() {
            assert!(path.is_absolute());
            assert!(path.parent().is_some());
        }
    }

    #[test]
    fn installer_puts_mingit_in_a_per_user_bundle() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let conf: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(root.join("tauri.conf.json")).unwrap())
                .unwrap();
        assert_eq!(conf["bundle"]["active"], true);
        let targets = conf["bundle"]["targets"].as_array().unwrap();
        assert!(targets.iter().any(|item| item == "nsis"));
        assert_eq!(
            conf["bundle"]["windows"]["nsis"]["installMode"],
            "currentUser"
        );
        let resources = conf["bundle"]["resources"].as_object().unwrap();
        assert!(resources.values().any(|item| item == "mingit/"));
        assert!(resources.keys().any(|item| item.ends_with("mingit/")));
        let features = conf["build"]["features"].as_array().unwrap();
        assert!(features.iter().any(|item| item == "window"));
        let languages = conf["bundle"]["windows"]["nsis"]["languages"]
            .as_array()
            .unwrap();
        assert!(languages.iter().any(|item| item == "SimpChinese"));
        let hooks = fs::read_to_string(root.join("windows").join("hooks.nsh")).unwrap();
        let probe = hooks.find("FileOpen").unwrap();
        let guard = hooks.find("odgit-git-elevate").unwrap();
        let elevate = hooks.find("runas").unwrap();
        assert!(probe < guard);
        assert!(guard < elevate);
        assert!(hooks.contains("IsUserAnAdmin"));
        assert!(hooks.contains("$INSTDIR\\mingit\\cmd\\git.exe"));
        assert!(!hooks.contains("RequestExecutionLevel"));
        let lock: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(root.join("mingit.lock.json")).unwrap())
                .unwrap();
        assert_eq!(lock["version"], "2.47.1.windows.1");
        assert_eq!(
            lock["sha256"],
            "50b04b55425b5c465d076cdb184f63a0cd0f86f6ec8bb4d5860114a713d2c29a"
        );
        assert_eq!(lock["file"], "MinGit-2.47.1-64-bit.zip");
    }

    #[cfg(unix)]
    #[test]
    fn commit_with_dash_c_inside_the_share_does_not_spawn() {
        let dir = tempfile::tempdir().unwrap();
        let share = dir.path().join("share");
        fs::create_dir(&share).unwrap();
        let marker = dir.path().join("spawned");
        let fake = dir.path().join("git");
        fs::write(
            &fake,
            format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
        )
        .unwrap();
        let mut perm = fs::metadata(&fake).unwrap().permissions();
        perm.set_mode(0o755);
        fs::set_permissions(&fake, perm).unwrap();
        let git = Git::new(
            fake,
            dir.path().join("logs"),
            PathCanon::new(),
            Some(path_str(&share)),
        );
        let err = git.commit(&share, "更新 2026-12-12 17:46").unwrap_err();
        assert!(!marker.exists(), "git must not be spawned");
        assert!(err.message.contains("不能在这里改"));
    }

    #[cfg(unix)]
    #[test]
    fn mapped_share_path_is_also_refused() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("spawned");
        let fake = dir.path().join("git");
        fs::write(
            &fake,
            format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
        )
        .unwrap();
        let mut perm = fs::metadata(&fake).unwrap().permissions();
        perm.set_mode(0o755);
        fs::set_permissions(&fake, perm).unwrap();
        let canon = PathCanon::with_drives([('Z', r"\\nas")]);
        let git = Git::new(
            fake,
            dir.path().join("logs"),
            canon,
            Some(r"\\nas\设计".to_string()),
        );
        let err = git
            .add(Path::new(r"Z:\设计\品牌站"), &["a.html".into()])
            .unwrap_err();
        assert!(!marker.exists());
        assert!(err.message.contains("不能在这里改"));
    }

    #[test]
    fn foreign_owner_push_fails_then_transport_safe_passes() {
        let dir = tempfile::tempdir().unwrap();
        let remote = dir.path().join("share-root").join("trial");
        let local = dir.path().join("local");
        fs::create_dir_all(&remote).unwrap();
        fs::create_dir_all(&local).unwrap();
        let git = Git::new(
            resolve_git(Path::new(env!("CARGO_MANIFEST_DIR")), None).unwrap(),
            dir.path().join("logs"),
            PathCanon::new(),
            Some(path_str(&dir.path().join("share-root"))),
        );
        fs::write(remote.join("page.html"), "v1\n").unwrap();
        git.bootstrap_share(
            &remote,
            &["page.html".into()],
            text::BOOTSTRAP_MESSAGE,
            "Link",
            "link@local",
        )
        .unwrap();
        git.config_set(&remote, "receive.denyCurrentBranch", "updateInstead")
            .unwrap();
        git.init_local(&local).unwrap();
        let url = git.canon().remote_url(&path_str(&remote));
        assert_eq!(git.remote_add(&local, &url).unwrap().code, 0);
        assert_eq!(
            git.execute(&local, &["fetch", "origin"], false)
                .unwrap()
                .code,
            0
        );
        let sha = git.rev_parse(&local, "origin/main").unwrap().stdout_str();
        assert_eq!(
            git.update_ref(&local, "refs/heads/users/link", &sha)
                .unwrap()
                .code,
            0
        );
        assert_eq!(
            git.symbolic_ref(&local, "HEAD", "refs/heads/users/link")
                .unwrap()
                .code,
            0
        );
        assert_eq!(git.read_tree(&local, "HEAD").unwrap().code, 0);
        fs::write(local.join("page.html"), "v2\n").unwrap();
        git.ensure_identity(&local, "Link", "link@local").unwrap();
        assert_eq!(git.add(&local, &["page.html".into()]).unwrap().code, 0);
        assert_eq!(git.commit(&local, "link edit").unwrap().code, 0);

        git.set_assume_foreign_owner(true);
        let failed = git
            .execute(&local, &["push", "-u", "origin", "users/link"], false)
            .unwrap();
        eprintln!("fail {}", failed.stderr_str());
        assert_eq!(failed.code, 128, "{}", failed.stderr_str());
        assert!(
            failed.stderr_str().contains("dubious ownership"),
            "{}",
            failed.stderr_str()
        );
        assert!(
            git.rev_parse(&remote, "refs/heads/users/link")
                .unwrap()
                .code
                != 0
        );

        let passed = git.push(&local, "users/link", true).unwrap();
        eprintln!("pass {}", passed.code);
        assert_eq!(passed.code, 0, "{}", passed.stderr_str());
        assert_eq!(
            git.rev_parse(&remote, "refs/heads/users/link")
                .unwrap()
                .code,
            0
        );
        assert_eq!(
            fs::read_to_string(remote.join("page.html")).unwrap(),
            "v1\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn reachable_share_is_not_unreadable_when_ownership_blocks_then_explicit_path_links() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("share-root");
        let remote = root.join("brand");
        let local = dir.path().join("local");
        fs::create_dir_all(&remote).unwrap();
        fs::create_dir_all(&local).unwrap();
        fs::write(remote.join("DESIGN.md"), "# 品牌站\n").unwrap();
        fs::write(local.join("page.html"), "keep-local\n").unwrap();
        let real = resolve_git(Path::new(env!("CARGO_MANIFEST_DIR")), None).unwrap();
        let fake = dir.path().join("git");
        let target = path_str(&remote);
        let script = format!(
            "#!/bin/sh\njoined=$(printf '%s\n' \"$@\")\ncase \"$joined\" in\n*\"safe.directory={target}\"*)\n  exec \"{real}\" \"$@\"\n  ;;\nesac\ncase \"$joined\" in\n*status*)\n  printf '%s\n' 'fatal: detected dubious ownership in repository at //192.168.0.111/共享磁盘' >&2\n  printf '%s\n' '//192.168.0.111/共享磁盘 may refer to a non-local directory' >&2\n  exit 128\n  ;;\nesac\nexec \"{real}\" \"$@\"\n",
            target = target,
            real = real.display(),
        );
        fs::write(&fake, script).unwrap();
        let mut perm = fs::metadata(&fake).unwrap().permissions();
        perm.set_mode(0o755);
        fs::set_permissions(&fake, perm).unwrap();
        let git = Git::new(
            fake,
            dir.path().join("logs"),
            PathCanon::new(),
            Some(path_str(&root)),
        );
        fs::write(remote.join("page.html"), "v1\n").unwrap();
        git.bootstrap_share(
            &remote,
            &["page.html".into(), "DESIGN.md".into()],
            text::BOOTSTRAP_MESSAGE,
            "Link",
            "link@local",
        )
        .unwrap();
        git.set_explicit_safe(false);
        let failed = git.status(&remote).unwrap();
        eprintln!("fail {}", failed.stderr_str());
        assert_eq!(failed.code, 128, "{}", failed.stderr_str());
        assert!(ownership_blocked(&failed.stderr_str()));
        assert!(fs::read_dir(&remote).is_ok());
        let labeled = share_git_error(&remote, &failed);
        assert_ne!(labeled.message, text::UNREADABLE);
        git.set_explicit_safe(true);
        let mut store = crate::config::Store::load(&dir.path().join("config.json")).unwrap();
        let linked = crate::link::confirm(
            &git,
            git.canon(),
            &mut store,
            &local,
            &remote,
            &path_str(&root),
            "Link",
            "Link",
        )
        .unwrap();
        eprintln!("pass {}", linked.user_branch);
        assert_eq!(linked.user_branch, "users/link");
        assert_eq!(
            fs::read_to_string(local.join("page.html")).unwrap(),
            "keep-local\n"
        );
        let values = explicit_safe_values(Path::new(r"\\192.168.0.111\共享磁盘\brand"));
        assert!(values
            .iter()
            .any(|item| item == "//192.168.0.111/共享磁盘/brand"));
        assert!(values
            .iter()
            .any(|item| item == "%(prefix)///192.168.0.111/共享磁盘/brand"));
    }
}
