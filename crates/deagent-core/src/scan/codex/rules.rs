//! Reads the command rules of Codex (`rules/*.rules`).

use super::{layer, Owner};
use crate::env::Env;
use crate::execrules::{statements, Arg, Statement};
use crate::model::*;
use crate::scan::{count, list, Found};
use crate::{rules, secrets};
use std::path::Path;

pub fn scan(env: &Env, dir: &Path, owner: Owner, scope: &str, found: &mut Found) {
    for name in list(dir).into_iter().filter(|n| n.ends_with(".rules")) {
        let file = dir.join(&name);
        let text = crate::textfile::read(&file).unwrap_or_else(|e| found.unreadable(env, &file, e));
        let Some(text) = text else { continue };
        let l = layer(env, &file, owner, scope, dir);
        let (mut blocked, mut asked) = (Vec::new(), Vec::new());
        for s in statements(&text) {
            let (title, f) = match s.name.as_str() {
                "prefix_rule" => command(&s),
                "network_rule" => website(&s),
                _ => continue,
            };
            match s.text_arg("decision") {
                Some("forbidden" | "deny") => blocked.push(title),
                Some("prompt") => asked.push(title),
                _ => {
                    let action = Action::RemoveText { file: file.clone(), text: s.text.clone() };
                    let f = l.finish(
                        f,
                        "rules",
                        Preset::Access,
                        vec![action],
                        "Codex uses the sandbox again, or asks you.",
                    );
                    found.add(if s.alone || owner == Owner::Managed {
                        f
                    } else {
                        f.manual("This rule is part of a larger script. Open the file and remove it there.", None)
                    });
                }
            }
        }
        for (items, title, summary) in [
            (blocked, "blocked command", "Codex cannot run these commands."),
            (asked, "command with a question", "Codex always asks you before these commands."),
        ] {
            if !items.is_empty() {
                let title = match title {
                    "blocked command" => count(items.len(), title),
                    _ if items.len() == 1 => format!("1 {title}"),
                    _ => format!("{} commands with a question", items.len()),
                };
                found.add(
                    l.protect(Area::Commands, "Limits", title, "rules", summary.into())
                        .detail("Rules", items.join("\n")),
                );
            }
        }
    }
}

/// All forms of a pattern such as `["gh", ["view", "list"]]`.
fn forms(pattern: &[Arg]) -> Vec<Vec<String>> {
    const MAX: usize = 32;
    let mut all: Vec<Vec<String>> = vec![Vec::new()];
    for part in pattern {
        let words: Vec<&str> = match part {
            Arg::Text(t) => vec![t],
            Arg::List(l) => {
                l.iter().filter_map(|a| if let Arg::Text(t) = a { Some(t.as_str()) } else { None }).collect()
            }
            Arg::Other => Vec::new(),
        };
        // A calculated word can be everything, so the known part ends here.
        if words.is_empty() || all.len() * words.len() > MAX {
            break;
        }
        all = all
            .iter()
            .flat_map(|f| words.iter().map(move |w| f.iter().cloned().chain([w.to_string()]).collect()))
            .collect();
    }
    all
}

fn shown(pattern: &[Arg]) -> String {
    pattern
        .iter()
        .map(|a| match a {
            Arg::Text(t) => t.clone(),
            Arg::List(l) => format!(
                "({})",
                l.iter()
                    .filter_map(|a| if let Arg::Text(t) = a { Some(t.as_str()) } else { None })
                    .collect::<Vec<_>>()
                    .join("|")
            ),
            Arg::Other => "…".into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn command(s: &Statement) -> (String, Finding) {
    let pattern: &[Arg] = match s.arg("pattern") {
        Some(Arg::List(l)) => l,
        _ => &[],
    };
    // `bash -lc "npm test"` permits one script, and not all code.
    let is_shell = |w: &str| matches!(w.rsplit('/').next(), Some("sh" | "bash" | "zsh"));
    let script = match pattern {
        [Arg::Text(shell), Arg::Text(flag), Arg::Text(script), ..]
            if is_shell(shell) && matches!(flag.as_str(), "-c" | "-lc") =>
        {
            Some(script)
        }
        _ => None,
    };
    let meaning = match script {
        Some(script) => rules::command(Some(script), "Codex"),
        None => forms(pattern)
            .iter()
            .map(|words| rules::command(Some(&format!("{} *", words.join(" "))), "Codex"))
            .max_by_key(|m| (m.risk, m.reach))
            .unwrap_or_else(|| rules::command(None, "Codex")),
    };
    let title = secrets::clean_command(&match script {
        Some(script) => script.clone(),
        None => format!("{} …", shown(pattern)),
    });
    let f = Finding::grant(meaning.area, meaning.group, title.clone())
        .summary(format!("{} It runs outside the sandbox.", meaning.summary))
        .access(&meaning.access)
        .reach(meaning.reach)
        .risk(meaning.risk)
        .detail("Reason", s.text_arg("justification").unwrap_or(""));
    (title, f)
}

fn website(s: &Statement) -> (String, Finding) {
    let host = s.text_arg("host").unwrap_or("Unknown website").to_string();
    let f = Finding::grant(Area::Commands, "Web rules", host.clone())
        .summary(format!("Commands of Codex can use {host} without a question."))
        .access(&[Access::UseNetwork])
        .risk(Risk::Low);
    (host, f)
}
