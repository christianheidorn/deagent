//! The operations of the app. The user interface gives only IDs. This module
//! gets the paths and actions from its own last scan, so the interface cannot
//! ask for a change to another file.

use crate::about::ABOUT;
use crate::backup::{self, BackupInfo};
use crate::env::Env;
use crate::model::{Finding, Report, Reset};
use crate::reset::{self, Outcome, StepResult};
use crate::scan::{self, Running};
use crate::settings::{self, Settings};
use std::sync::{Arc, Mutex, MutexGuard};

pub struct Session {
    env: Env,
    report: Mutex<Option<Arc<Report>>>,
    /// Only one scan, reset or restore can run at a time.
    busy: Mutex<()>,
}

impl Session {
    pub fn new(env: Env) -> Self {
        Session { env, report: Mutex::new(None), busy: Mutex::new(()) }
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.busy.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn last_report(&self) -> Result<Arc<Report>, String> {
        self.report.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or_else(|| "Scan this Mac first.".to_string())
    }

    fn finding(&self, id: &str) -> Result<Finding, String> {
        self.last_report()?
            .findings
            .iter()
            .find(|f| f.id == id)
            .cloned()
            .ok_or_else(|| "The item does not exist now. Scan again.".to_string())
    }

    pub fn scan(&self, progress: scan::Progress) -> Arc<Report> {
        let _busy = self.lock();
        let report = Arc::new(scan::scan(&self.env, &self.settings(), progress));
        *self.report.lock().unwrap_or_else(|e| e.into_inner()) = Some(report.clone());
        report
    }

    pub fn reset(&self, ids: &[String]) -> Result<Outcome, String> {
        let _busy = self.lock();
        reset::apply(&self.env, &*self.last_report()?, ids, &self.running())
    }

    pub fn backups(&self) -> Vec<BackupInfo> {
        backup::list(&self.env)
    }

    pub fn restore(&self, id: &str) -> Result<Vec<StepResult>, String> {
        let _busy = self.lock();
        backup::restore(&self.env, id, &self.running())
    }

    pub fn delete_backup(&self, id: &str) -> Result<(), String> {
        let _busy = self.lock();
        backup::delete(&self.env, id)
    }

    /// The space that all backups use, in bytes.
    pub fn backups_size(&self) -> u64 {
        backup::size(&self.env)
    }

    /// Deletes old backups, if the user turned this on in the settings.
    pub fn delete_old_backups(&self) -> usize {
        let _busy = self.lock();
        self.settings().keep_backups_days.map_or(0, |days| backup::delete_older(&self.env, days))
    }

    pub fn settings(&self) -> Settings {
        settings::load(&self.env)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        settings::save(&self.env, settings).map_err(|e| format!("The app could not save the settings: {e}."))
    }

    /// The programs of the assistants that run now.
    pub fn running(&self) -> Running {
        scan::running(&self.env)
    }

    /// Shows the file of an entry in Finder.
    pub fn show_in_finder(&self, id: &str) -> Result<(), String> {
        let source = self.finding(id)?.source.ok_or("This item has no file.")?;
        self.open(&["-R", &source.path.to_string_lossy()])
    }

    /// Opens the settings page or website for an entry with a manual reset.
    pub fn open_link(&self, id: &str) -> Result<(), String> {
        match self.finding(id)?.reset {
            Reset::Manual { link: Some(link), .. } => self.open(&[&link.url]),
            _ => Err("This item has no link.".into()),
        }
    }

    pub fn open_full_disk_access(&self) -> Result<(), String> {
        self.open(&["x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles"])
    }

    pub fn show_backups(&self) -> Result<(), String> {
        let dir = self.env.backups_dir();
        if !dir.is_dir() {
            return Err("There are no backups yet.".into());
        }
        self.open(&[&dir.to_string_lossy()])
    }

    /// Opens a page about this app, for example the source code.
    pub fn open_page(&self, page: &str) -> Result<(), String> {
        self.open(&[ABOUT.page(page).ok_or("This page is not online.")?])
    }

    fn open(&self, args: &[&str]) -> Result<(), String> {
        match self.env.runner.run("/usr/bin/open", args) {
            Ok(out) if out.ok => Ok(()),
            Ok(out) => Err(out.stderr.trim().to_string()),
            Err(e) => Err(e.to_string()),
        }
    }
}
