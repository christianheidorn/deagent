//! One settings file of an assistant, and the usual way to report its entries.

use super::{text, Found};
use crate::env::Env;
use crate::jsonfile::path as keys;
use crate::model::*;
use crate::secrets;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// The settings of the user, for example `~/.claude/settings.json`
    User,
    /// Settings in a project that only this user has
    Local,
    /// Settings in a project. Other people can use them too.
    Shared,
    /// A file from an administrator
    Managed,
}

#[derive(Clone, Copy)]
pub struct Layer<'a> {
    pub app: App,
    pub env: &'a Env,
    pub file: &'a Path,
    pub owner: Owner,
    pub scope: &'a str,
    /// The folder that relative paths start from.
    pub base: &'a Path,
}

impl Layer<'_> {
    /// `true` if the settings are for all projects.
    pub fn is_wide(&self) -> bool {
        matches!(self.owner, Owner::User | Owner::Managed)
    }

    /// Adds the scope, the source and the correct type of reset.
    pub fn finish(&self, f: Finding, key: &str, preset: Preset, actions: Vec<Action>, effect: &str) -> Finding {
        let f = f.apps(&[self.app]).scope(self.scope).source(self.env.source(self.file, Some(key)));
        match self.owner {
            Owner::User | Owner::Local => f.auto(preset, actions, effect),
            Owner::Shared => f
                .detail("Note", "This file can be part of a git repository, so other people can use it.")
                .auto(Preset::Pick, actions, format!("{effect} This changes a project file.")),
            Owner::Managed => f.manual("Your organization controls this setting. Speak to your administrator.", None),
        }
    }

    pub fn key(&self, path: &[&str]) -> Action {
        Action::RemoveKey { file: self.file.to_path_buf(), path: keys(path) }
    }

    pub fn item(&self, path: &[&str], value: impl Into<Value>) -> Action {
        Action::RemoveItem { file: self.file.to_path_buf(), path: keys(path), value: value.into() }
    }

    pub fn protect(&self, area: Area, group: &str, title: String, key: &str, summary: String) -> Finding {
        Finding::protection(area, group, title)
            .apps(&[self.app])
            .summary(summary)
            .scope(self.scope)
            .source(self.env.source(self.file, Some(key)))
    }

    /// Reports the hooks. Claude Code and Codex use the same structure.
    pub fn hooks(&self, events: Option<&Value>, found: &mut Found) {
        let who = self.app.coder();
        // The same command often listens to many events. Show it one time.
        let mut by_command: BTreeMap<String, (Vec<String>, Vec<Action>)> = BTreeMap::new();
        for (event, entries) in events.and_then(Value::as_object).into_iter().flatten() {
            for entry in entries.as_array().into_iter().flatten() {
                let commands: Vec<String> = entry
                    .get("hooks")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|h| {
                        let what = ["command", "url", "prompt", "server"].iter().find_map(|k| text(h, k));
                        secrets::clean_command(what.unwrap_or("Unknown hook"))
                    })
                    .collect();
                let slot = by_command.entry(commands.join("\n")).or_default();
                slot.0.push(match text(entry, "matcher") {
                    Some(m) if !m.is_empty() => format!("{event} ({m})"),
                    _ => event.clone(),
                });
                slot.1.push(self.item(&["hooks", event], entry.clone()));
            }
        }
        for (command, (events, actions)) in by_command {
            // Hooks on these events can block an action, so they can be a protection.
            let can_block = events.iter().any(|e| e.starts_with("PreToolUse") || e.starts_with("PermissionRequest"));
            let title = command.lines().next().unwrap_or("Hook").to_string();
            let mut f = Finding::grant(Area::Automation, "Hooks", title)
                .summary(format!("{who} runs this command automatically, with your rights."))
                .access(&[Access::RunCommands])
                .reach(if self.is_wide() { Reach::Account } else { Reach::Project })
                .risk(Risk::Medium)
                .detail("Runs at", events.join(", "));
            if command.lines().count() > 1 {
                f = f.detail("All commands", command.clone());
            }
            if can_block {
                f = f.detail(
                    "Caution",
                    format!(
                        "This hook can block actions. If it is a protection, a reset gives {} more access.",
                        self.app.name()
                    ),
                );
            }
            found.add(self.finish(
                f,
                "hooks",
                if can_block { Preset::Pick } else { Preset::CleanSlate },
                actions,
                &format!("{who} does not run this command."),
            ));
        }
    }
}
