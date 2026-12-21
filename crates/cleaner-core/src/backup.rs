//! Keeps everything that a reset changes, so that the user can bring it back.
//!
//! Each backup is a folder with a `manifest.json`. The manifest is on the disk
//! before a change starts, so a backup is complete also after a crash.

use crate::env::Env;
use crate::reset::{edit_file, start_agent, StepResult};
use crate::scan::Running;
use crate::textfile::{self, fingerprint};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use time::macros::format_description;
use time::{Duration, OffsetDateTime};

/// One step that brings something back.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Undo {
    InsertKey { file: PathBuf, path: Vec<String>, index: usize, value: Value },
    InsertItem { file: PathBuf, path: Vec<String>, index: usize, value: Value },
    SetValue { file: PathBuf, path: Vec<String>, old: Option<Value>, new: Value },
    InsertText { file: PathBuf, text: String },
    MoveBack { from: PathBuf, to: PathBuf },
    StartAgent { plist: PathBuf },
}

impl Undo {
    /// The settings file that this step changes.
    fn file(&self) -> Option<&Path> {
        match self {
            Undo::InsertKey { file, .. }
            | Undo::InsertItem { file, .. }
            | Undo::SetValue { file, .. }
            | Undo::InsertText { file, .. } => Some(file),
            _ => None,
        }
    }

    fn target(&self) -> &Path {
        match self {
            Undo::MoveBack { to, .. } => to,
            Undo::StartAgent { plist } => plist,
            u => u.file().unwrap_or(Path::new("")),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub title: String,
    pub undo: Undo,
}

/// A settings file before and after the reset. If nothing changed it since, a
/// restore can bring back each byte.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Whole {
    pub file: PathBuf,
    /// The copy of the old file.
    pub copy: PathBuf,
    /// The fingerprint of the text after the reset.
    pub after: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub created_at: String,
    pub restored_at: Option<String>,
    /// The titles of all entries that the reset included.
    pub titles: Vec<String>,
    /// The titles that a restore cannot bring back.
    pub permanent: Vec<String>,
    /// In the order of the changes. A restore goes from last to first.
    pub steps: Vec<Entry>,
    /// Backups of older versions do not have this list.
    #[serde(default)]
    pub files: Vec<Whole>,
}

pub struct Backup {
    pub dir: PathBuf,
    pub manifest: Manifest,
    copies: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct BackupInfo {
    pub id: String,
    pub created_at: String,
    pub restored_at: Option<String>,
    pub titles: Vec<String>,
    pub permanent: Vec<String>,
    pub can_restore: bool,
}

pub fn timestamp() -> String {
    format_time(OffsetDateTime::now_utc())
}

fn format_time(time: OffsetDateTime) -> String {
    time.format(format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z")).unwrap_or_default()
}

/// The time in a backup ID, for example `20261221165746`.
fn digits(time: &str) -> String {
    time.chars().filter(char::is_ascii_digit).collect()
}

pub fn private_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

impl Backup {
    pub fn create(env: &Env) -> io::Result<Backup> {
        let base = env.backups_dir();
        private_dir(&base)?;
        let created_at = timestamp();
        let name = digits(&created_at);
        let dir = (0..100)
            .map(|n| base.join(if n == 0 { name.clone() } else { format!("{name}-{n}") }))
            .find(|d| !d.exists())
            .ok_or_else(|| io::Error::other("There is no free backup name"))?;
        private_dir(&dir)?;
        let backup = Backup { dir, manifest: Manifest { created_at, ..Manifest::default() }, copies: 0 };
        backup.save()?;
        Ok(backup)
    }

    pub fn id(&self) -> String {
        self.dir.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn save(&self) -> io::Result<()> {
        let file = self.dir.join("manifest.json");
        let temp = self.dir.join("manifest.json.new");
        let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temp)?;
        serde_json::to_writer_pretty(&mut f, &self.manifest)?;
        f.sync_all()?;
        fs::rename(temp, file)
    }

    /// Gives a free path in the backup.
    pub fn slot(&mut self, original: &Path) -> PathBuf {
        self.copies += 1;
        let name = original.file_name().unwrap_or_default().to_string_lossy();
        self.dir.join(format!("{:03}-{name}", self.copies))
    }

    /// Copies a file before a change. The copy is private, because the file
    /// can contain keys.
    pub fn copy(&mut self, file: &Path) -> io::Result<PathBuf> {
        let data = fs::read(file)?;
        let to = self.slot(file);
        let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&to)?;
        io::Write::write_all(&mut f, &data)?;
        Ok(to)
    }
}

/// The backup folder, and the one from the time of the old app name.
fn folders(env: &Env) -> [PathBuf; 2] {
    [env.backups_dir(), env.old_backups_dir()]
}

fn open(env: &Env, id: &str) -> Result<Backup, String> {
    // The ID is a folder name. It must not lead out of the backup folder.
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return Err("This is not a backup ID.".into());
    }
    let dirs = folders(env).map(|d| d.join(id));
    let dir = dirs.iter().find(|d| d.is_dir()).unwrap_or(&dirs[0]).clone();
    let text =
        fs::read_to_string(dir.join("manifest.json")).map_err(|e| format!("The backup is not readable: {e}."))?;
    let manifest = serde_json::from_str(&text).map_err(|e| format!("The backup is damaged: {e}."))?;
    Ok(Backup { dir, manifest, copies: 0 })
}

pub fn list(env: &Env) -> Vec<BackupInfo> {
    let mut all: Vec<BackupInfo> = folders(env)
        .iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .filter_map(|e| open(env, &e.file_name().to_string_lossy()).ok())
        .map(|b| BackupInfo {
            id: b.id(),
            can_restore: b.manifest.restored_at.is_none() && !b.manifest.steps.is_empty(),
            created_at: b.manifest.created_at,
            restored_at: b.manifest.restored_at,
            titles: b.manifest.titles,
            permanent: b.manifest.permanent,
        })
        .collect();
    all.sort_by(|a, b| b.id.cmp(&a.id));
    all
}

/// Deletes a backup. Nothing can bring it back.
pub fn delete(env: &Env, id: &str) -> Result<(), String> {
    let backup = open(env, id)?;
    fs::remove_dir_all(&backup.dir).map_err(|e| format!("The backup is still there: {e}."))
}

/// Deletes the backups that are older than this number of days.
pub fn delete_older(env: &Env, days: u16) -> usize {
    let limit = digits(&format_time(OffsetDateTime::now_utc() - Duration::days(days.into())));
    let is_old = |id: &str| id.split('-').next().is_some_and(|time| time.len() == limit.len() && time < limit.as_str());
    list(env).iter().filter(|b| is_old(&b.id) && delete(env, &b.id).is_ok()).count()
}

/// The space on the disk that all backups use.
pub fn size(env: &Env) -> u64 {
    folders(env)
        .iter()
        .filter(|d| d.is_dir())
        .flat_map(|d| ignore::WalkBuilder::new(d).standard_filters(false).follow_links(false).build())
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

pub fn restore(env: &Env, id: &str, running: &Running) -> Result<Vec<StepResult>, String> {
    let mut backup = open(env, id)?;
    if backup.manifest.restored_at.is_some() {
        return Err("You restored this backup before.".into());
    }
    let moves = |u: &Undo| matches!(u, Undo::MoveBack { .. });
    if let Some(app) = backup.manifest.steps.iter().find_map(|s| running.holds(env, s.undo.target(), moves(&s.undo))) {
        return Err(format!("{app} is open. Quit it, then restore the backup."));
    }
    let steps: Vec<Entry> = backup.manifest.steps.iter().rev().cloned().collect();
    let mut results = Vec::new();
    for group in steps.chunk_by(|a, b| a.undo.file().is_some() && a.undo.file() == b.undo.file()) {
        match group[0].undo.file() {
            Some(file) if restore_whole(&backup.manifest, file) => {
                results.extend(group.iter().map(|s| StepResult::new(&s.title, None)));
            }
            Some(file) => {
                let mut messages = Vec::new();
                let done = edit_file(
                    file,
                    |doc| {
                        messages = group.iter().map(|s| doc.undo(&s.undo)).collect();
                        Ok(())
                    },
                    |_| Ok(()),
                );
                for (i, step) in group.iter().enumerate() {
                    let message = match &done {
                        Err(e) => Some(e.clone()),
                        Ok(()) => messages.get(i).cloned().flatten(),
                    };
                    results.push(StepResult::new(&step.title, message));
                }
            }
            None => results.push(StepResult::new(&group[0].title, undo_other(env, &group[0].undo).err())),
        }
    }
    backup.manifest.restored_at = Some(timestamp());
    backup.save().map_err(|e| format!("The backup file is not up to date: {e}."))?;
    Ok(results)
}

/// Puts the old file back if no program changed the file after the reset.
fn restore_whole(manifest: &Manifest, file: &Path) -> bool {
    let Some(whole) = manifest.files.iter().find(|w| w.file == file) else { return false };
    let same = fs::read_to_string(file).is_ok_and(|now| fingerprint(&now) == whole.after);
    same && fs::read_to_string(&whole.copy).and_then(|old| textfile::replace(file, &old)).is_ok()
}

fn undo_other(env: &Env, undo: &Undo) -> Result<(), String> {
    match undo {
        Undo::MoveBack { from, to } => {
            if fs::symlink_metadata(from).is_err() {
                return Err("The backup does not contain this file.".into());
            }
            if fs::symlink_metadata(to).is_ok() {
                return Err(format!("A newer {} exists. The old one stays in the backup.", env.show(to)));
            }
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::rename(from, to).map_err(|e| e.to_string())
        }
        Undo::StartAgent { plist } => start_agent(env, plist),
        _ => Ok(()),
    }
}
