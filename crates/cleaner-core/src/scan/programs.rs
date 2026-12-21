//! Finds the installed programs of the assistants, and the ones that run now.
//!
//! The Claude app and the ChatGPT app have their own copies of Claude Code and
//! Codex, so they do not need a copy for the terminal. References:
//! https://code.claude.com/docs/en/desktop#claude-code-version-in-the-code-tab
//! https://code.claude.com/docs/en/setup#uninstall-claude-code
//! https://learn.chatgpt.com/docs/codex/cli

use super::codex::locked_use_plugin;
use super::history::{add_up, size};
use super::{list, Found};
use crate::env::{normalize, Env};
use crate::model::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// An installed desktop app of an assistant.
pub struct DesktopApp {
    pub app: App,
    pub bundle_id: String,
    pub path: PathBuf,
    version: Option<String>,
}

/// The group in the lists and the name in a sentence.
pub fn names(bundle_id: &str) -> Option<(&'static str, &'static str)> {
    Some(match bundle_id {
        "com.anthropic.claudefordesktop" => ("Claude app", "The Claude app"),
        "com.openai.codex" => ("ChatGPT app", "The ChatGPT app"),
        "com.openai.chat" => ("ChatGPT Classic", "ChatGPT Classic"),
        "com.openai.atlas" => ("ChatGPT Atlas", "ChatGPT Atlas"),
        "com.openai.sky.CUAService" => ("Codex Computer Use", "The helper app Codex Computer Use"),
        "com.anthropic.claude-code" => ("Claude Code", "Claude Code"),
        _ => return None,
    })
}

/// The bundle ID decides, because the old and the new ChatGPT app can have
/// the same file name.
pub fn desktop_apps(env: &Env) -> Vec<DesktopApp> {
    let mut all = Vec::new();
    for dir in [env.root.join("Applications"), env.home.join("Applications"), env.codex_home.join("computer-use")] {
        for name in list(&dir).into_iter().filter(|n| n.ends_with(".app")) {
            let path = dir.join(&name);
            let info = plist::Value::from_file(path.join("Contents/Info.plist")).ok();
            let text = |key: &str| info.as_ref()?.as_dictionary()?.get(key)?.as_string().map(str::to_string);
            let bundle_id = text("CFBundleIdentifier").unwrap_or_default();
            let (app, bundle_id) = if name == "Claude.app" {
                (App::Claude, "com.anthropic.claudefordesktop".into())
            } else if bundle_id.starts_with("com.openai.") {
                (App::ChatGpt, bundle_id)
            } else {
                continue;
            };
            all.push(DesktopApp { app, bundle_id, path, version: text("CFBundleShortVersionString") });
        }
    }
    all
}

/// `true` if the desktop app with the coding sessions is on this Mac.
pub fn has_main_app(apps: &[DesktopApp], app: App) -> bool {
    apps.iter()
        .any(|a| a.app == app && names(&a.bundle_id).is_some_and(|(g, _)| g == "Claude app" || g == "ChatGPT app"))
}

/// The assistants that are on this Mac, or that left their settings here.
pub fn present(env: &Env) -> Vec<App> {
    let apps = desktop_apps(env);
    TOOLS
        .iter()
        .filter(|t| {
            let settings = match t.app {
                App::Claude => {
                    env.config_dir.is_dir()
                        || env.desktop_dir().is_dir()
                        || env.global_files().iter().any(|f| f.exists())
                }
                App::ChatGpt => {
                    env.codex_home.is_dir()
                        || env.chatgpt_dirs().iter().any(|d| d.is_dir())
                        || env.chatgpt_classic_dir().is_dir()
                }
            };
            settings || apps.iter().any(|a| a.app == t.app) || !commands(env, t).is_empty()
        })
        .map(|t| t.app)
        .collect()
}

pub fn scan(env: &Env, found: &mut Found) {
    for a in desktop_apps(env) {
        let (group, _) = names(&a.bundle_id).unwrap_or(("ChatGPT app", ""));
        let name = if group == "ChatGPT app" && a.bundle_id != "com.openai.codex" {
            a.path.file_stem().map_or(group.into(), |n| n.to_string_lossy().into_owned())
        } else {
            group.to_string()
        };
        let mut f = Finding::note(Area::Programs, group, name)
            .apps(&[a.app])
            .summary(match a.bundle_id.as_str() {
                "com.anthropic.claudefordesktop" => "The desktop app. Its Code tab uses its own copy of Claude Code.",
                "com.openai.codex" => "The desktop app. It uses its own copy of Codex.",
                "com.openai.chat" => "The older chat app. OpenAI replaces it with the new ChatGPT app.",
                "com.openai.atlas" => "The web browser of OpenAI, with ChatGPT in it.",
                "com.openai.sky.CUAService" => "The ChatGPT app uses this helper to control your Mac.",
                _ => "An app of OpenAI.",
            })
            .scope(version_text(a.version))
            .source(env.source(&a.path, None));
        if a.bundle_id == "com.openai.codex" && locked_use_plugin(env).is_some() {
            f = f.detail("Caution", "Locked Use is on. Turn it off in Settings > Computer Use first. If not, you possibly cannot unlock this Mac.");
        }
        found.add(f.manual(
            if a.path.starts_with(&env.codex_home) {
                "Remove the plugin Computer Use in the settings of the ChatGPT app."
            } else {
                "Quit the app and move it to the Trash in Finder."
            },
            None,
        ));
    }
    for tool in &TOOLS {
        for command in commands(env, tool) {
            found.add(explain(env, tool, &command));
        }
    }
}

/// A command for the terminal, and the ways to install it.
struct Tool {
    app: App,
    command: &'static str,
    /// The folder of the npm package.
    package: &'static str,
    /// The start of the names of the Homebrew casks.
    cask: &'static str,
}

const TOOLS: [Tool; 2] = [
    Tool { app: App::Claude, command: "claude", package: "@anthropic-ai/claude-code", cask: "claude-code" },
    Tool { app: App::ChatGpt, command: "codex", package: "@openai/codex", cask: "codex" },
];

/// The copies of a command, in the places where installers put them.
fn commands(env: &Env, tool: &Tool) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = [".local/bin", ".npm-global/bin", ".bun/bin", ".volta/bin", "Library/pnpm"]
        .iter()
        .map(|p| env.home.join(p))
        .collect();
    if tool.app == App::Claude {
        dirs.push(env.home.join(".claude/local"));
    }
    for (versions, bin) in [
        (".nvm/versions/node", "bin"),
        (".local/share/fnm/node-versions", "installation/bin"),
        (".local/share/mise/installs/node", "bin"),
        (".asdf/installs/nodejs", "bin"),
    ] {
        let versions = env.home.join(versions);
        dirs.extend(list(&versions).iter().map(|v| versions.join(v).join(bin)));
    }
    dirs.push(env.root.join("opt/homebrew/bin"));
    dirs.push(env.root.join("usr/local/bin"));
    dirs.into_iter().map(|d| d.join(tool.command)).filter(|c| c.symlink_metadata().is_ok()).collect()
}

/// How a copy of a command goes away.
enum Removal {
    Move(Vec<PathBuf>),
    Command(String),
    Manual(&'static str),
}

fn explain(env: &Env, tool: &Tool, command: &Path) -> Finding {
    let (installer, removal) = installer(env, tool, command);
    let f = Finding::note(Area::Programs, "Terminal", format!("{} for the terminal ({installer})", tool.app.coder()))
        .apps(&[tool.app])
        .summary(format!("This is the {} command in your terminal.", tool.command))
        .scope(version_text(version(command)))
        .source(env.source(command, None));
    match removal {
        Removal::Move(paths) => {
            let (mut files, mut bytes) = (0, 0);
            for p in &paths {
                add_up(p, &mut files, &mut bytes);
            }
            f.detail("Size", size(bytes))
                .detail("Files", paths.iter().map(|p| env.show(p)).collect::<Vec<_>>().join("\n"))
                .auto(
                    Preset::Pick,
                    paths.into_iter().map(|path| Action::MoveAway { path }).collect(),
                    "The app moves these files into a backup.",
                )
        }
        Removal::Command(c) => {
            f.manual(format!("Another tool installed this copy. Run this command in Terminal: {c}"), None)
        }
        Removal::Manual(text) => f.manual(text, None),
    }
}

fn installer(env: &Env, tool: &Tool, command: &Path) -> (&'static str, Removal) {
    let in_home = |p: &str| env.home.join(p);
    let run = |name: &str| Removal::Command(format!("{name} {}", tool.package));
    let unknown = || {
        let text = "This app does not know how this copy was installed. Remove it with the tool that installed it.";
        ("unknown installer", Removal::Manual(text))
    };
    let package = Path::new("node_modules").join(tool.package);
    if command.starts_with(in_home(".volta")) {
        return ("Volta", run("volta uninstall"));
    }
    if command.starts_with(in_home(".bun")) {
        return ("Bun", run("bun remove -g"));
    }
    if command.starts_with(in_home("Library/pnpm")) {
        return ("pnpm", run("pnpm remove -g"));
    }
    let old = in_home(".claude/local");
    if command.starts_with(&old) {
        return if old.join(&package).is_dir() { ("old installer", Removal::Move(vec![old])) } else { unknown() };
    }
    // A command that is not a link can be a script that the user made.
    let Some(target) = std::fs::read_link(command).ok().zip(command.parent()).map(|(t, dir)| normalize(&dir.join(t)))
    else {
        return unknown();
    };
    let files = match tool.app {
        App::Claude => in_home(".local/share/claude"),
        // The other folders in `~/.codex` are settings.
        App::ChatGpt => env.codex_home.join("packages/standalone"),
    };
    if target.starts_with(&files) {
        // Codex has a second link for a helper program.
        let helper = command.with_file_name(format!("{}-code-mode-host", tool.command));
        let helper = std::fs::read_link(&helper).ok().filter(|t| t.starts_with(&files)).map(|_| helper);
        let paths = [command.to_path_buf()].into_iter().chain(helper).chain([files]).collect();
        return ("standard installer", Removal::Move(paths));
    }
    if target.iter().any(|p| p == "ChatGPT.app" || p == "Codex.app") {
        return (
            "ChatGPT app",
            if command.starts_with(&env.home) {
                Removal::Move(vec![command.to_path_buf()])
            } else {
                Removal::Manual("This is a link to the copy in the ChatGPT app. An administrator can delete the link.")
            },
        );
    }
    if let Some(package) = target.ancestors().find(|p| p.ends_with(&package)) {
        let yours = command.starts_with(&env.home) && package.starts_with(&env.home);
        return (
            "npm",
            if yours {
                Removal::Move(vec![command.to_path_buf(), package.to_path_buf()])
            } else {
                run("npm uninstall -g")
            },
        );
    }
    let mut parts = target.iter().skip_while(|p| *p != "Caskroom").skip(1);
    if let Some(cask) = parts.next().and_then(|p| p.to_str()).filter(|p| p.starts_with(tool.cask)) {
        return ("Homebrew", Removal::Command(format!("brew uninstall --cask {cask}")));
    }
    unknown()
}

fn version_text(version: Option<String>) -> String {
    version.map_or("Version not known".into(), |v| format!("Version {v}"))
}

/// Reads the version from the file path or the package file. Does not start
/// the program.
fn version(command: &Path) -> Option<String> {
    let real = std::fs::canonicalize(command).ok()?;
    // `versions/2.1.0`, `Caskroom/claude-code/2.1.0/claude` or
    // `releases/0.142.0-aarch64-apple-darwin/bin/codex`
    let names = real.iter().rev().take(3).map(|n| n.to_string_lossy());
    if let Some(name) = names.into_iter().find(|n| n.starts_with(|c: char| c.is_ascii_digit())) {
        return name.split("-aarch64").next()?.split("-x86_64").next().map(str::to_string);
    }
    real.ancestors().skip(1).take(3).find_map(|d| {
        let v = crate::jsonfile::read(&d.join("package.json")).ok()??;
        super::text(&v, "version").map(str::to_string)
    })
}

/// Adds a caution to each copy for the terminal that other entries use.
pub fn add_cautions(env: &Env, findings: &mut [Finding]) {
    let jobs: Vec<(String, String)> = findings
        .iter()
        .filter(|f| f.area == Area::Automation && f.group == "Background jobs")
        .map(|f| {
            let command = f.details.iter().find(|d| d.label == "Command").map_or(&f.title, |d| &d.value);
            (f.title.clone(), command.clone())
        })
        .collect();
    // The JetBrains add-on has no copy of its own:
    // https://code.claude.com/docs/en/jetbrains
    let editors: Vec<String> = findings
        .iter()
        .filter(|f| f.source.as_ref().is_some_and(|s| s.path.ends_with("claude-code-jetbrains-plugin")))
        .map(|f| f.scope.clone())
        .collect();
    for f in findings.iter_mut().filter(|f| f.area == Area::Programs && f.group == "Terminal") {
        let Some(source) = &f.source else { continue };
        let Some(tool) = TOOLS.iter().find(|t| f.apps == [t.app]) else { continue };
        let short = source.path.strip_prefix(&env.home).unwrap_or(&source.path).display().to_string();
        let stops: Vec<String> =
            jobs.iter().filter(|(_, c)| uses(c, tool.command, &short)).map(|(title, _)| title.clone()).collect();
        let mut text = Vec::new();
        if !stops.is_empty() {
            text.push(format!(
                "These background jobs use the {} command and can stop: {}.",
                tool.command,
                stops.join("; ")
            ));
        }
        if tool.app == App::Claude && !editors.is_empty() {
            text.push(format!("The Claude Code add-on in {} needs a claude command.", editors.join(", ")));
        }
        if !text.is_empty() {
            f.details.push(Detail { label: "Caution".into(), value: text.join(" ") });
        }
    }
}

/// `true` if a command line starts the program by its name or by this path.
fn uses(command: &str, name: &str, path: &str) -> bool {
    command
        .split(|c: char| c.is_whitespace() || "\"';&|()".contains(c))
        .any(|word| word == name || word.ends_with(&format!("/{}", path.trim_start_matches('/'))))
}

/// The programs of the assistants that run now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Running {
    pub claude_app: bool,
    /// Sessions of the Code tab. They use the copy of the Claude app.
    pub app_sessions: usize,
    pub terminal_sessions: usize,
    /// The new ChatGPT app or ChatGPT Classic
    pub chatgpt_app: bool,
    /// Sessions of the `codex` command
    pub codex_sessions: usize,
}

impl Running {
    /// The open app that has this file in memory. `moves` is `true` if the
    /// whole file goes away. The ChatGPT app accepts a change of its settings
    /// while it is open, but not a move of its data.
    pub fn holds(&self, env: &Env, path: &Path, moves: bool) -> Option<&'static str> {
        if self.claude_app && path.starts_with(env.desktop_dir()) {
            return Some("The Claude app");
        }
        let codex = moves && path.starts_with(&env.codex_home) && !path.starts_with(env.codex_home.join("packages"));
        let data =
            path.starts_with(env.chatgpt_classic_dir()) || env.chatgpt_dirs().iter().any(|d| path.starts_with(d));
        (self.chatgpt_app && (codex || data)).then_some("The ChatGPT app")
    }
}

pub fn running(env: &Env) -> Running {
    let mut r = Running::default();
    let Ok(out) = env.runner.run("/bin/ps", &["-axo", "comm="]) else { return r };
    for line in out.stdout.lines().map(str::trim) {
        if line.ends_with("/Claude.app/Contents/MacOS/Claude") {
            r.claude_app = true;
        } else if line.ends_with("/ChatGPT.app/Contents/MacOS/ChatGPT")
            || line.ends_with("/Codex.app/Contents/MacOS/Codex")
        {
            r.chatgpt_app = true;
        } else if line.ends_with("/claude") && line.contains("/Application Support/Claude/") {
            r.app_sessions += 1;
        } else if line == "claude"
            || line.ends_with("/bin/claude")
            || line.contains("/claude/versions/")
            || line.contains("/@anthropic-ai/claude-code")
        {
            r.terminal_sessions += 1;
        } else if line == "codex"
            || (line.ends_with("/codex") && !line.contains(".app/") && !line.contains("/extensions/"))
        {
            r.codex_sessions += 1;
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::uses;

    #[test]
    fn a_job_uses_a_command_by_name_or_path() {
        let uses = |command, path| uses(command, "claude", path);
        let path = ".local/bin/claude";
        assert!(uses("0 9 * * 1 /Users/a/.local/bin/claude -p \"x\"", path));
        assert!(uses("cd /tmp && claude -p x", path));
        assert!(uses("$HOME/.local/bin/claude -p x", path));
        assert!(!uses("/opt/homebrew/bin/claude -p x", path));
        assert!(!uses("/usr/bin/open -a claude-notes", path));
        assert!(uses("/opt/homebrew/bin/claude -p x", "/opt/homebrew/bin/claude"));
    }
}
