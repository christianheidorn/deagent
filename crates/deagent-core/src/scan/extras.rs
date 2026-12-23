//! Finds skills, agents, commands and plugins for all projects.

use super::{count, list, some_names, text, Found};
use crate::env::Env;
use crate::jsonfile::path as keys;
use crate::model::*;
use serde_json::Value;
use std::path::Path;

pub fn scan(env: &Env, found: &mut Found) {
    for (folder, word, summary) in [
        ("skills", "skill", "Claude can use these instructions and scripts in all projects."),
        ("agents", "agent", "Claude can start these agents in all projects."),
        ("commands", "command", "You and Claude can use these commands in all projects."),
        ("output-styles", "output style", "These files change how Claude writes and works."),
        ("rules", "rule file", "Claude reads these instructions in all projects."),
    ] {
        let dir = env.config_dir.join(folder);
        let names = list(&dir);
        if names.is_empty() {
            continue;
        }
        let free: Vec<String> = names.iter().filter(|n| gives_itself_access(&dir.join(n))).cloned().collect();
        let mut f = Finding::grant(Area::Extensions, "Skills and agents", count(names.len(), word))
            .summary(summary)
            .access(&[Access::RunCommands])
            .reach(Reach::Account)
            .risk(if free.is_empty() { Risk::Low } else { Risk::Medium })
            .source(env.source(&dir, None))
            .detail("Names", some_names(&names));
        if !free.is_empty() {
            f = f.detail("Use tools without a question", some_names(&free));
        }
        found.add(f.auto(
            Preset::CleanSlate,
            vec![Action::MoveAway { path: dir }],
            "Claude Code does not have these files. The backup keeps them.",
        ));
    }

    let plugins = env.config_dir.join("plugins");
    let file = plugins.join("installed_plugins.json");
    if let Some(v) = found.json(env, &file) {
        for (id, entry) in v.get("plugins").and_then(Value::as_object).into_iter().flatten() {
            let (name, market) = id.split_once('@').unwrap_or((id, ""));
            let version = entry.as_array().and_then(|a| a.first()).and_then(|e| text(e, "version")).unwrap_or("");
            found.add(
                Finding::grant(Area::Extensions, "Installed plugins", name)
                    .summary("The files of this plugin are on this Mac. Claude Code can load them.")
                    .access(&[Access::RunCommands])
                    .reach(Reach::Account)
                    .risk(Risk::Low)
                    .source(env.source(&file, Some("plugins")))
                    .detail("From", market)
                    .detail("Version", version)
                    .auto(
                        Preset::CleanSlate,
                        vec![Action::RemoveKey { file: file.clone(), path: keys(&["plugins", id]) }],
                        "Claude Code does not know this plugin. You can install it again.",
                    ),
            );
        }
    }
    let synced = plugins.join("synced");
    if !list(&synced).is_empty() {
        found.add(
            Finding::grant(Area::Extensions, "Installed plugins", "Plugins from your Claude account")
                .summary("Claude Code gets these plugins from your Claude account.")
                .access(&[Access::RunCommands])
                .reach(Reach::Account)
                .risk(Risk::Low)
                .source(env.source(&synced, None))
                .manual(
                    "Claude Code gets these files again while you are signed in. Turn the plugins off on claude.ai.",
                    Some(("Open claude.ai settings", "https://claude.ai/settings".into())),
                ),
        );
    }
}

/// `true` if the file asks for tools or a permission mode for itself.
fn gives_itself_access(path: &Path) -> bool {
    let file = if path.is_dir() { path.join("SKILL.md") } else { path.to_path_buf() };
    let Ok(text) = std::fs::read_to_string(file) else { return false };
    let mut lines = text.lines();
    lines.next().is_some_and(|l| l.trim() == "---")
        && lines
            .take_while(|l| l.trim() != "---")
            .any(|l| l.starts_with("allowed-tools:") || l.replace(' ', "") == "permissionMode:bypassPermissions")
}
