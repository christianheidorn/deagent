//! The Mac that the scan looks at. Tests and the demo use a different home
//! folder and a `Runner` that does not start system tools.

use crate::model::{Reach, Source};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

pub struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Starts the macOS command line tools.
pub trait Runner: Send + Sync {
    fn run(&self, program: &str, args: &[&str]) -> std::io::Result<Output>;
}

pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> std::io::Result<Output> {
        let out = Command::new(program).args(args).output()?;
        Ok(Output {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// Starts nothing. The demo mode uses it, so that a demo cannot change macOS.
pub struct NoRunner;

impl Runner for NoRunner {
    fn run(&self, _: &str, _: &[&str]) -> std::io::Result<Output> {
        Ok(Output { ok: true, stdout: String::new(), stderr: String::new() })
    }
}

#[derive(Clone)]
pub struct Env {
    pub home: PathBuf,
    /// `/` on a real Mac. Tests use a folder.
    pub root: PathBuf,
    /// The Claude Code configuration folder, usually `~/.claude`.
    pub config_dir: PathBuf,
    /// The Codex folder, usually `~/.codex`. The ChatGPT app uses it too.
    pub codex_home: PathBuf,
    pub user: String,
    pub runner: Arc<dyn Runner>,
}

impl Env {
    /// A Mac with the standard folders.
    pub(crate) fn standard(home: PathBuf, root: PathBuf, user: String, runner: Arc<dyn Runner>) -> Self {
        Env { config_dir: home.join(".claude"), codex_home: home.join(".codex"), home, root, user, runner }
    }

    /// The Mac of the current user.
    pub fn system() -> Option<Self> {
        let folder = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let user = std::env::var("USER").unwrap_or_default();
        let mut env = Env::standard(folder("HOME")?, "/".into(), user, Arc::new(SystemRunner));
        if let Some(dir) = folder("CLAUDE_CONFIG_DIR") {
            env.config_dir = dir;
        }
        if let Some(dir) = folder("CODEX_HOME") {
            env.codex_home = dir;
        }
        Some(env)
    }

    /// A Mac in a folder, for tests and demos. It starts no system tools.
    pub fn sandbox(base: &Path, runner: Arc<dyn Runner>) -> Self {
        Env::standard(base.join("Users/demo"), base.to_path_buf(), "demo".into(), runner)
    }

    pub fn app_support(&self) -> PathBuf {
        self.home.join("Library/Application Support")
    }

    /// The data folder of the Claude desktop app.
    pub fn desktop_dir(&self) -> PathBuf {
        self.app_support().join("Claude")
    }

    /// The data folders of the ChatGPT app.
    pub fn chatgpt_dirs(&self) -> Vec<PathBuf> {
        ["com.openai.codex", "Codex", "OpenAI/Codex"].iter().map(|d| self.app_support().join(d)).collect()
    }

    /// The data folder of ChatGPT Classic, the older chat app.
    pub fn chatgpt_classic_dir(&self) -> PathBuf {
        self.app_support().join("com.openai.chat")
    }

    /// The folder of this app: the settings and the backups.
    pub fn app_dir(&self) -> PathBuf {
        self.app_support().join("DeAgent")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.app_dir().join("Backups")
    }

    /// The backups from the time when this app had the name Claude Cleaner.
    pub fn old_backups_dir(&self) -> PathBuf {
        self.app_support().join("Claude Cleaner/Backups")
    }

    /// The files that hold the global state of Claude Code.
    pub fn global_files(&self) -> Vec<PathBuf> {
        let mut files = vec![self.home.join(".claude.json")];
        let in_config_dir = self.config_dir.join(".claude.json");
        if !files.contains(&in_config_dir) {
            files.push(in_config_dir);
        }
        files
    }

    pub fn show(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }

    pub fn source(&self, path: &Path, key: Option<&str>) -> Source {
        Source { path: path.to_path_buf(), display: self.show(path), key: key.map(str::to_string) }
    }

    /// Makes a full path from a path in a settings file.
    pub fn expand(&self, text: &str, relative_to: &Path) -> PathBuf {
        let text = text.trim();
        if text == "~" {
            self.home.clone()
        } else if let Some(rest) = text.strip_prefix("~/") {
            self.home.join(rest)
        } else if text.starts_with('/') {
            normalize(Path::new(text))
        } else {
            normalize(&relative_to.join(text))
        }
    }

    /// How far access to this folder goes.
    pub fn folder_reach(&self, path: &Path) -> Reach {
        let path = normalize(path);
        if self.home == path {
            Reach::Account
        } else if self.home.starts_with(&path) {
            Reach::Mac
        } else if path.parent() == Some(self.home.as_path())
            && path.file_name().is_some_and(|n| BIG_FOLDERS.iter().any(|b| n == OsStr::new(b)))
        {
            Reach::Account
        } else {
            Reach::Project
        }
    }

    /// `true` for folders that make macOS show a permission dialog.
    pub fn is_protected_by_macos(&self, path: &Path) -> bool {
        if path.starts_with(self.root.join("Volumes")) {
            return true;
        }
        let Ok(rest) = path.strip_prefix(&self.home) else {
            return false;
        };
        match rest.components().next() {
            Some(Component::Normal(first)) => {
                PROTECTED_FOLDERS.iter().any(|p| first == OsStr::new(p))
                    || rest.starts_with("Library/Mobile Documents")
                    || rest.starts_with("Library/CloudStorage")
            }
            _ => false,
        }
    }
}

const BIG_FOLDERS: &[&str] = &["Library", "Documents", "Desktop", "Downloads", ".ssh"];

pub const PROTECTED_FOLDERS: &[&str] = &["Desktop", "Documents", "Downloads", "Movies", "Music", "Pictures"];

/// Removes `.` and `..` without a look at the disk.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Env {
        Env::standard("/Users/a".into(), "/".into(), "a".into(), Arc::new(NoRunner))
    }

    #[test]
    fn reach_grows_with_the_folder() {
        let e = env();
        assert_eq!(e.folder_reach(Path::new("/Users/a/Code/x")), Reach::Project);
        assert_eq!(e.folder_reach(Path::new("/Users/a/Documents")), Reach::Account);
        assert_eq!(e.folder_reach(Path::new("/Users/a")), Reach::Account);
        assert_eq!(e.folder_reach(Path::new("/Users/a/Code/../..")), Reach::Mac);
        assert_eq!(e.folder_reach(Path::new("/")), Reach::Mac);
    }

    #[test]
    fn paths_expand() {
        let e = env();
        let base = Path::new("/Users/a/Code/x");
        assert_eq!(e.expand("~/b", base), Path::new("/Users/a/b"));
        assert_eq!(e.expand("../y", base), Path::new("/Users/a/Code/y"));
        assert_eq!(e.show(Path::new("/Users/a/b")), "~/b");
    }

    #[test]
    fn protected_folders_are_known() {
        let e = env();
        assert!(e.is_protected_by_macos(Path::new("/Users/a/Documents/x")));
        assert!(e.is_protected_by_macos(Path::new("/Volumes/Disk/x")));
        assert!(!e.is_protected_by_macos(Path::new("/Users/a/Code/x")));
    }
}
