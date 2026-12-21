//! Runs all scanners and puts their results together.

mod background;
mod browsers;
mod codex;
mod desktop;
mod extras;
mod global;
mod history;
mod layer;
mod mac;
mod programs;
mod projects;
mod servers;
mod settings;
mod signins;

use crate::env::Env;
use crate::model::*;
use crate::settings::Settings;
use crate::textfile::ReadError;
use crate::{jsonfile, tomlfile};
use serde_json::Value;
use std::ffi::OsStr;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use programs::present;
pub use programs::{running, Running};

pub type Progress<'a> = &'a (dyn Fn(&str) + Sync);

/// The results of one scanner.
#[derive(Default)]
pub struct Found {
    pub findings: Vec<Finding>,
    pub gaps: Vec<Gap>,
}

impl Found {
    pub fn add(&mut self, f: Finding) {
        self.findings.push(f);
    }

    pub fn gap(&mut self, title: impl Into<String>, reason: impl Into<String>, fda: bool) {
        self.gaps.push(Gap { title: title.into(), reason: reason.into(), needs_full_disk_access: fda });
    }

    /// Reads a JSON file. Records a gap if the file exists but is not readable.
    pub fn json(&mut self, env: &Env, path: &Path) -> Option<Value> {
        jsonfile::read(path).unwrap_or_else(|e| self.unreadable(env, path, e))
    }

    /// Reads a TOML file in the same way.
    pub fn toml(&mut self, env: &Env, path: &Path) -> Option<Value> {
        tomlfile::read(path).unwrap_or_else(|e| self.unreadable(env, path, e))
    }

    pub fn unreadable<T>(&mut self, env: &Env, path: &Path, error: ReadError) -> Option<T> {
        match error {
            ReadError::NoAccess => self.gap(env.show(path), "macOS does not let this app read the file.", true),
            ReadError::Damaged(e) => self.gap(env.show(path), e, false),
        }
        None
    }

    fn merge(&mut self, other: Found) {
        self.findings.extend(other.findings);
        self.gaps.extend(other.gaps);
    }
}

pub fn scan(env: &Env, settings: &Settings, progress: Progress) -> Report {
    let start = Instant::now();
    let full_disk_access = mac::has_full_disk_access(env);

    progress("Claude Code settings");
    let mut all = Found::default();
    let mut known = global::scan(env, &mut all);
    settings::scan_user(env, &mut all);
    settings::scan_managed(env, &mut all);
    progress("Codex settings");
    known.extend(codex::scan(env, &mut all));
    known.sort();
    known.dedup();

    // These scanners do not depend on each other.
    type Scanner = fn(&Env, &mut Found);
    let scanners: [(&str, Scanner); 10] = [
        ("Installed programs", programs::scan),
        ("macOS permissions", mac::scan),
        ("Claude desktop app", desktop::scan),
        ("ChatGPT and Codex", codex::scan_data),
        ("Browsers and editors", browsers::scan),
        ("Background jobs", background::scan),
        ("Plugins and skills", extras::scan),
        ("Sign-ins and keys", signins::scan),
        ("Stored history", history::scan),
        ("Computer use", desktop::scan_computer_use),
    ];
    let parts: Mutex<Vec<(usize, Found)>> = Mutex::new(Vec::new());
    let mut projects_checked = 0;
    std::thread::scope(|s| {
        for (i, (name, run)) in scanners.iter().enumerate() {
            let parts = &parts;
            s.spawn(move || {
                let mut found = Found::default();
                run(env, &mut found);
                parts.lock().unwrap().push((i, found));
                progress(name);
            });
        }
        progress("Project folders");
        let mut found = Found::default();
        projects_checked = projects::scan(env, &known, full_disk_access, settings.external_disks, &mut found);
        parts.lock().unwrap().push((scanners.len(), found));
    });
    let mut parts = parts.into_inner().unwrap();
    parts.sort_by_key(|(i, _)| *i);
    for (_, found) in parts {
        all.merge(found);
    }

    let mut findings: Vec<Finding> = all.findings.into_iter().map(Finding::seal).collect();
    programs::add_cautions(env, &mut findings);
    let installed = programs::desktop_apps(env);
    for f in &mut findings {
        f.shared = match f.apps[..] {
            [App::Claude] => programs::has_main_app(&installed, App::Claude) && is_shared_by_claude(env, f),
            [App::ChatGpt] => programs::has_main_app(&installed, App::ChatGpt) && is_shared_by_chatgpt(env, f),
            _ => false,
        };
    }
    findings.sort_by(|a, b| {
        a.area
            .cmp(&b.area)
            .then(b.risk.cmp(&a.risk))
            .then(b.reach.cmp(&a.reach))
            .then_with(|| a.group.cmp(&b.group))
            .then_with(|| a.title.cmp(&b.title))
    });
    let mut seen = std::collections::HashSet::new();
    findings.retain(|f| seen.insert(f.id.clone()));

    let present = present(env);
    let apps = [App::Claude, App::ChatGpt]
        .into_iter()
        .filter(|a| present.contains(a) || findings.iter().any(|f| f.apps.contains(a)))
        .collect();

    Report {
        apps,
        findings,
        gaps: all.gaps,
        full_disk_access,
        projects_checked,
        duration_ms: start.elapsed().as_millis() as u64,
        scanned_at: crate::backup::timestamp(),
    }
}

/// `true` if local sessions in the Code tab of the Claude app use the same
/// setting or file. Reference:
/// https://code.claude.com/docs/en/desktop#shared-configuration
fn is_shared_by_claude(env: &Env, f: &Finding) -> bool {
    /// The Code tab does not use these settings.
    const ONLY_TERMINAL: [&str; 4] =
        ["claudeInChromeDefaultEnabled", "fileSuggestion", "skipDangerousModePermissionPrompt", "statusLine"];
    let Some(source) = &f.source else { return false };
    let path = &source.path;
    match f.area {
        Area::Programs | Area::SignIns => return false,
        Area::History => return ["projects", "CLAUDE.md"].iter().any(|n| *path == env.config_dir.join(n)),
        _ => {}
    }
    if f.scope == "Claude app" || source.key.as_deref().is_some_and(|k| ONLY_TERMINAL.contains(&k)) {
        return false;
    }
    path.starts_with(&env.config_dir)
        || env.global_files().contains(path)
        || path.iter().any(|part| part == OsStr::new(".claude"))
        || path.ends_with(".mcp.json")
}

/// `true` if the ChatGPT app uses the same setting or file as Codex.
/// Reference: https://learn.chatgpt.com/docs/config-file/config-basic
fn is_shared_by_chatgpt(env: &Env, f: &Finding) -> bool {
    let Some(source) = &f.source else { return false };
    // The words in these entries say ChatGPT already.
    let only_app = source.key.as_deref().is_some_and(|k| k.starts_with("computer_use") || k.starts_with("browser_use"));
    let in_codex =
        source.path.starts_with(&env.codex_home) || source.path.iter().any(|part| part == OsStr::new(".codex"));
    f.area != Area::Programs && f.scope != "ChatGPT app" && !only_app && in_codex
}

/// Reads a string value.
fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn is_true(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool) == Some(true)
}

/// Reads a list of strings.
fn strings(v: Option<&Value>) -> impl Iterator<Item = &str> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
}

/// `1 rule`, `2 rules`.
fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// Shows the first names of a list.
fn some_names(names: &[String]) -> String {
    const MAX: usize = 12;
    let mut s = names.iter().take(MAX).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > MAX {
        s.push_str(&format!(" and {} more", names.len() - MAX));
    }
    s
}

/// The names in a folder that do not start with a dot, in order.
fn list(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_unstable();
    names
}
