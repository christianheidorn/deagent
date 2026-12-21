//! Finds project folders with settings of the assistants, and reads them.

use super::layer::Owner;
use super::settings::scan_file;
use super::{codex, count, list, present, servers, Found};
use crate::env::{Env, PROTECTED_FOLDERS};
use crate::model::*;
use ignore::{WalkBuilder, WalkState};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Folders with many files and no projects of their own.
const SKIP: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    "vendor",
    ".venv",
    "venv",
    "Pods",
    "DerivedData",
    ".cache",
    ".npm",
    ".nvm",
    ".cargo",
    ".rustup",
    ".Trash",
    ".gradle",
    ".m2",
    ".pyenv",
    ".rbenv",
    ".bun",
    ".docker",
    ".orbstack",
    "__pycache__",
    ".next",
    ".tox",
    "site-packages",
];
/// The last four are copies of a Mac that Time Machine made.
const SKIP_ENDINGS: &[&str] = &[
    ".app",
    ".photoslibrary",
    ".xcodeproj",
    ".framework",
    ".bundle",
    ".backup",
    ".backupdb",
    ".previous",
    ".inprogress",
];
const MAX_DEPTH: usize = 9;

/// Gives the number of project folders with settings.
pub fn scan(env: &Env, known: &[PathBuf], full_disk_access: bool, external_disks: bool, found: &mut Found) -> usize {
    let mut places = vec![env.home.clone()];
    // Without Full Disk Access, macOS asks the user about each disk.
    if external_disks && full_disk_access {
        places.extend(disks(env));
    }
    let mut projects: BTreeSet<PathBuf> = places.iter().flat_map(|p| search(env, p, full_disk_access)).collect();
    let mut not_read = 0;
    for dir in known {
        if !full_disk_access && env.is_protected_by_macos(dir) {
            not_read += 1;
        } else if dir.is_dir() {
            projects.insert(dir.clone());
        }
    }
    if !full_disk_access {
        let folders = PROTECTED_FOLDERS.join(", ");
        found.gap(
            "Projects in protected folders",
            format!(
                "The scan did not look in {folders} and on external disks.{}",
                if not_read > 0 {
                    format!(" You used an assistant in {} there.", count(not_read, "project"))
                } else {
                    String::new()
                }
            ),
            true,
        );
    }
    // The global settings are not a project.
    projects.retain(|p| p.join(".claude") != env.config_dir && p.join(".codex") != env.codex_home && *p != env.home);
    let present = present(env);
    for dir in &projects {
        let scope = format!("Project {}", env.show(dir));
        scan_claude(env, dir, &scope, found);
        codex::scan_project(env, dir, &scope, found);
        for (app, folders) in ADD_ONS {
            if present.contains(app) {
                add_ons(env, *app, dir, folders, &scope, found);
            }
        }
    }
    projects.len()
}

/// The external disks. The start disk is only a link in this folder.
fn disks(env: &Env) -> Vec<PathBuf> {
    let folder = env.root.join("Volumes");
    let is_disk = |p: &PathBuf| p.symlink_metadata().is_ok_and(|m| m.is_dir());
    list(&folder).iter().map(|name| folder.join(name)).filter(is_disk).collect()
}

fn search(env: &Env, place: &Path, full_disk_access: bool) -> BTreeSet<PathBuf> {
    let home = env.home.clone();
    let hits = Mutex::new(BTreeSet::new());
    WalkBuilder::new(place)
        .standard_filters(false)
        .follow_links(false)
        .same_file_system(true)
        .max_depth(Some(MAX_DEPTH))
        .threads(std::thread::available_parallelism().map_or(4, |n| n.get().min(8)))
        .filter_entry(move |e| {
            if !e.file_type().is_some_and(|t| t.is_dir()) {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if SKIP.contains(&name.as_ref()) || SKIP_ENDINGS.iter().any(|s| name.ends_with(s)) {
                return false;
            }
            let at_home = e.path().parent() == Some(home.as_path());
            !(at_home && (name == "Library" || (!full_disk_access && PROTECTED_FOLDERS.contains(&name.as_ref()))))
        })
        .build_parallel()
        .run(|| {
            Box::new(|entry| {
                let Ok(entry) = entry else {
                    return WalkState::Continue;
                };
                let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
                let name = entry.file_name();
                let ours = [".claude", ".codex", ".agents"].iter().any(|n| name == *n);
                if (is_dir && ours) || (!is_dir && name == ".mcp.json") {
                    if let Some(parent) = entry.path().parent() {
                        hits.lock().unwrap().insert(parent.to_path_buf());
                    }
                    if is_dir {
                        return WalkState::Skip;
                    }
                }
                WalkState::Continue
            })
        });
    hits.into_inner().unwrap()
}

fn scan_claude(env: &Env, dir: &Path, scope: &str, found: &mut Found) {
    let claude = dir.join(".claude");
    scan_file(env, &claude.join("settings.json"), Owner::Shared, scope, dir, found);
    scan_file(env, &claude.join("settings.local.json"), Owner::Local, scope, dir, found);

    let file = dir.join(".mcp.json");
    if let Some(v) = found.json(env, &file) {
        for (name, entry) in v.get("mcpServers").and_then(Value::as_object).into_iter().flatten() {
            let mut f = servers::explain(App::Claude, name, entry);
            f.group = "Project servers".into();
            f.kind = Kind::Note;
            found.add(
                f.summary("This project contains the server. Claude Code starts it only after your approval.")
                    .scope(scope)
                    .source(env.source(&file, Some("mcpServers")))
                    .manual(
                        "The server is part of the project. Reset its approval, or remove it from the project file.",
                        None,
                    ),
            );
        }
    }
}

/// The folders in a project with add-ons, and the words for them.
type Folders = &'static [(&'static str, &'static str)];
const ADD_ONS: &[(App, Folders)] = &[
    (
        App::Claude,
        &[
            (".claude/skills", "skill"),
            (".claude/agents", "agent"),
            (".claude/commands", "command"),
            (".claude/workflows", "workflow"),
        ],
    ),
    (App::ChatGpt, &[(".agents/skills", "skill"), (".codex/skills", "skill"), (".codex/agents", "agent")]),
];

fn add_ons(env: &Env, app: App, dir: &Path, folders: Folders, scope: &str, found: &mut Found) {
    let all: Vec<(&str, usize, &str)> = folders
        .iter()
        .map(|(folder, word)| (*folder, list(&dir.join(folder)).len(), *word))
        .filter(|(_, n, _)| *n > 0)
        .collect();
    let Some((first, ..)) = all.first() else { return };
    let parts: Vec<String> = all.iter().map(|(_, n, word)| count(*n, word)).collect();
    let place = dir.join(first);
    found.add(
        Finding::note(Area::Extensions, "Add-ons in projects", env.show(dir))
            .apps(&[app])
            .summary(format!("This project contains {} for {}.", parts.join(", "), app.coder()))
            .access(&[Access::RunCommands])
            .reach(Reach::Project)
            .scope(scope)
            .source(env.source(place.parent().unwrap_or(&place), None))
            .manual("These files are part of the project. Remove them in the project folder.", None),
    );
}
