//! Removes the access that the user selected. Each change goes into a backup
//! first.

use crate::backup::{Backup, Entry, Undo, Whole};
use crate::document::Document;
use crate::env::{normalize, Env};
use crate::model::*;
use crate::scan::Running;
use crate::textfile::{self, ReadError};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize)]
pub struct StepResult {
    pub title: String,
    pub ok: bool,
    pub message: Option<String>,
}

impl StepResult {
    pub fn new(title: &str, problem: Option<String>) -> Self {
        StepResult { title: title.to_string(), ok: problem.is_none(), message: problem }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub backup_id: String,
    pub results: Vec<StepResult>,
}

pub fn apply(env: &Env, report: &Report, ids: &[String], running: &Running) -> Result<Outcome, String> {
    let selected: Vec<(&Finding, &Vec<Action>)> = report
        .findings
        .iter()
        .filter(|f| ids.contains(&f.id))
        .filter_map(|f| match &f.reset {
            Reset::Auto { actions, .. } => Some((f, actions)),
            _ => None,
        })
        .collect();
    if selected.is_empty() {
        return Err("There is nothing to reset.".into());
    }
    let mut backup =
        Backup::create(env).map_err(|e| format!("The app could not make a backup, so it changed nothing: {e}."))?;
    let mut problems: Vec<Option<String>> = vec![None; selected.len()];

    let mut edits: BTreeMap<&Path, Vec<(usize, &Action)>> = BTreeMap::new();
    let mut others: Vec<(usize, &Action)> = Vec::new();
    for (i, (_, actions)) in selected.iter().enumerate() {
        let moves = |a: &Action| matches!(a, Action::MoveAway { .. });
        let holder = actions.iter().find_map(|a| running.holds(env, target(a)?, moves(a)));
        if let Some(app) = holder {
            // The open app holds this data in memory and would write it again.
            problems[i] = Some(format!("{app} is open. Quit it and try again."));
            continue;
        }
        for action in *actions {
            match action {
                Action::RemoveKey { file, .. }
                | Action::RemoveItem { file, .. }
                | Action::SetValue { file, .. }
                | Action::RemoveText { file, .. } => edits.entry(file).or_default().push((i, action)),
                _ => others.push((i, action)),
            }
        }
    }

    for (file, actions) in edits {
        if let Err(e) = apply_edits(&mut backup, file, &actions, &selected) {
            for (i, _) in actions {
                problems[i] = Some(e.clone());
            }
        }
    }
    for (i, action) in others {
        if problems[i].is_none() {
            problems[i] = apply_other(env, &mut backup, &selected[i].0.title, action).err();
        }
    }

    for ((finding, actions), problem) in selected.iter().zip(&problems) {
        if problem.is_none() {
            backup.manifest.titles.push(finding.title.clone());
            if !actions.iter().all(Action::can_undo) {
                backup.manifest.permanent.push(finding.title.clone());
            }
        }
    }
    if backup.manifest.titles.is_empty() && backup.manifest.steps.is_empty() {
        let _ = fs::remove_dir_all(&backup.dir);
    } else {
        backup.save().map_err(|e| format!("The reset is complete, but the backup list is not: {e}."))?;
    }
    Ok(Outcome {
        backup_id: backup.id(),
        results: selected.iter().zip(problems).map(|((f, _), p)| StepResult::new(&f.title, p)).collect(),
    })
}

fn target(action: &Action) -> Option<&Path> {
    match action {
        Action::RemoveKey { file, .. }
        | Action::RemoveItem { file, .. }
        | Action::SetValue { file, .. }
        | Action::RemoveText { file, .. } => Some(file),
        Action::MoveAway { path } => Some(path),
        Action::StopAgent { plist, .. } => Some(plist),
        _ => None,
    }
}

/// Changes a settings file. Starts again if another program changes the file
/// at the same time. `ready` gets the new text before the app writes it.
pub fn edit_file(
    file: &Path,
    mut change: impl FnMut(&mut Document) -> Result<(), String>,
    mut ready: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let stamp = |f: &Path| fs::metadata(f).map(|m| (m.mtime(), m.mtime_nsec(), m.len(), m.ino())).ok();
    for _ in 0..5 {
        let before = stamp(file);
        let mut doc = match Document::open(file) {
            Ok(Some(d)) => d,
            Ok(None) => return Err("The file does not exist now.".into()),
            Err(ReadError::NoAccess) => return Err("macOS does not let this app read the file.".into()),
            Err(ReadError::Damaged(e)) => return Err(e),
        };
        change(&mut doc)?;
        let text = doc.text()?;
        ready(&text)?;
        if stamp(file) == before {
            return textfile::replace(file, &text).map_err(|e| format!("The file did not change: {e}."));
        }
    }
    Err("Another program changes this file at this time. Quit it and try again.".into())
}

fn apply_edits(
    backup: &mut Backup,
    file: &Path,
    actions: &[(usize, &Action)],
    selected: &[(&Finding, &Vec<Action>)],
) -> Result<(), String> {
    let copy =
        backup.copy(file).map_err(|e| format!("The app could not copy the file, so it changed nothing: {e}."))?;
    let start = backup.manifest.steps.len();
    let backup = RefCell::new(backup);
    let result = edit_file(
        file,
        |doc| {
            let steps = &mut backup.borrow_mut().manifest.steps;
            steps.truncate(start);
            for (i, action) in actions {
                if let Some(undo) = doc.apply(action) {
                    let title = selected[*i].0.title.clone();
                    steps.push(Entry { title, undo });
                }
            }
            Ok(())
        },
        |text| {
            let mut backup = backup.borrow_mut();
            backup.manifest.files.retain(|w| w.file != file);
            backup.manifest.files.push(Whole {
                file: file.to_path_buf(),
                copy: copy.clone(),
                after: textfile::fingerprint(text),
            });
            backup.save().map_err(|e| format!("The app could not save the backup, so it changed nothing: {e}."))
        },
    );
    if result.is_err() {
        let mut backup = backup.borrow_mut();
        backup.manifest.steps.truncate(start);
        backup.manifest.files.retain(|w| w.file != file);
        let _ = backup.save();
    }
    result
}

/// Makes sure that a move can touch only files of this user.
fn is_safe_to_move(env: &Env, path: &Path) -> bool {
    if normalize(path) != path {
        return false;
    }
    let deep = |base: &Path, n: usize| path.strip_prefix(base).is_ok_and(|r| r.components().count() >= n);
    deep(&env.home, 2) || deep(&env.config_dir, 1) || deep(&env.codex_home, 1)
}

fn user_domain(env: &Env) -> Result<String, String> {
    let uid = fs::metadata(&env.home).map_err(|e| e.to_string())?.uid();
    Ok(format!("gui/{uid}"))
}

pub fn start_agent(env: &Env, plist: &Path) -> Result<(), String> {
    let domain = user_domain(env)?;
    run(env, "/bin/launchctl", &["bootstrap", &domain, &plist.to_string_lossy()])
}

fn run(env: &Env, program: &str, args: &[&str]) -> Result<(), String> {
    match env.runner.run(program, args) {
        Ok(out) if out.ok => Ok(()),
        Ok(out) => {
            let text = if out.stderr.trim().is_empty() { out.stdout } else { out.stderr };
            Err(format!("macOS refused the change: {}", text.trim()))
        }
        Err(e) => Err(format!("macOS could not start the tool: {e}.")),
    }
}

fn apply_other(env: &Env, backup: &mut Backup, title: &str, action: &Action) -> Result<(), String> {
    match action {
        Action::MoveAway { path } => {
            if !is_safe_to_move(env, path) {
                return Err("The app does not move this path.".into());
            }
            if fs::symlink_metadata(path).is_err() {
                return Ok(());
            }
            let to: PathBuf = backup.slot(path);
            backup
                .manifest
                .steps
                .push(Entry { title: title.to_string(), undo: Undo::MoveBack { from: to.clone(), to: path.clone() } });
            let result = backup.save().and_then(|()| fs::rename(path, &to));
            result.map_err(|e| {
                backup.manifest.steps.pop();
                let _ = backup.save();
                if e.kind() == io::ErrorKind::CrossesDevices {
                    "This item is on a different disk than the backup. Remove it in Finder.".to_string()
                } else {
                    format!("The item did not move: {e}.")
                }
            })
        }
        Action::StopAgent { label, plist } => {
            let domain = user_domain(env)?;
            // An error here usually means that the job does not run.
            let _ = run(env, "/bin/launchctl", &["bootout", &format!("{domain}/{label}")]);
            backup
                .manifest
                .steps
                .push(Entry { title: title.to_string(), undo: Undo::StartAgent { plist: plist.clone() } });
            Ok(())
        }
        Action::ResetMacPermission { service, bundle_id } => {
            run(env, "/usr/bin/tccutil", &["reset", service, bundle_id])
        }
        Action::DeleteKeychainItem { service, account } => {
            let mut args = vec!["delete-generic-password", "-s", service.as_str()];
            if !account.is_empty() {
                args.extend(["-a", account.as_str()]);
            }
            run(env, "/usr/bin/security", &args)
        }
        _ => Ok(()),
    }
}
