//! Finds what Codex and the ChatGPT app keep in their folders: skills,
//! scheduled tasks, sign-ins and recordings.

use crate::env::Env;
use crate::jsonfile::path as keys;
use crate::model::*;
use crate::scan::{count, list, present, some_names, strings, text, Found};
use std::path::Path;

pub fn scan(env: &Env, found: &mut Found) {
    add_ons(env, found);
    scheduled_tasks(env, found);
    remote_control(env, found);
    sign_ins(env, found);
    computer_history(env, found);
    locked_use(env, found);
}

fn add_ons(env: &Env, found: &mut Found) {
    let home = &env.codex_home;
    for (dir, word, summary) in [
        (
            env.home.join(".agents/skills"),
            "skill",
            "Codex can use these instructions and scripts in all projects. Other AI tools can use this folder too.",
        ),
        (home.join("skills"), "skill", "Codex can use these instructions and scripts in all projects."),
        (home.join("agents"), "agent", "Codex can start these agents in all projects."),
        (home.join("prompts"), "command", "You can use these commands in all projects."),
    ] {
        let names = list(&dir);
        // Other tools use the folder `~/.agents` too.
        if names.is_empty() || (!dir.starts_with(home) && !present(env).contains(&App::ChatGpt)) {
            continue;
        }
        found.add(
            Finding::grant(Area::Extensions, "Skills and agents", count(names.len(), word))
                .apps(&[App::ChatGpt])
                .summary(summary)
                .access(&[Access::RunCommands])
                .reach(Reach::Account)
                .risk(Risk::Low)
                .source(env.source(&dir, None))
                .detail("Names", some_names(&names))
                .auto(
                    Preset::CleanSlate,
                    vec![Action::MoveAway { path: dir }],
                    "Codex does not have these files. The backup keeps them.",
                ),
        );
    }
    let dir = home.join("plugins");
    if !list(&dir).is_empty() {
        found.add(
            Finding::grant(Area::Extensions, "Installed plugins", "Plugin files")
                .apps(&[App::ChatGpt])
                .summary("The files of your plugins are on this Mac. Codex can load them.")
                .access(&[Access::RunCommands])
                .reach(Reach::Account)
                .risk(Risk::Low)
                .source(env.source(&dir, None))
                .auto(
                    Preset::CleanSlate,
                    vec![Action::MoveAway { path: dir }],
                    "Codex does not have the plugin files. You can install the plugins again.",
                ),
        );
    }
}

fn scheduled_tasks(env: &Env, found: &mut Found) {
    let dir = env.codex_home.join("automations");
    for name in list(&dir) {
        let task = dir.join(&name);
        let Some(v) = found.toml(env, &task.join("automation.toml")) else { continue };
        let paused = text(&v, "status").is_some_and(|s| s.eq_ignore_ascii_case("paused"));
        let folders: Vec<String> = strings(v.get("cwds")).map(|d| env.show(Path::new(d))).collect();
        let mut f = Finding::grant(Area::Automation, "Scheduled tasks", text(&v, "name").unwrap_or(&name))
            .apps(&[App::ChatGpt])
            .summary(if paused {
                "This task is paused. The ChatGPT app can start it again."
            } else {
                "The ChatGPT app runs this task on a schedule, without you."
            })
            .access(&[Access::RunCommands, Access::ReadFiles, Access::ChangeFiles])
            .reach(Reach::Account)
            .risk(if paused { Risk::Low } else { Risk::Medium })
            .scope("ChatGPT app")
            .source(env.source(&task, None))
            .detail("Schedule", text(&v, "rrule").unwrap_or(""))
            .detail("Folders", folders.join("\n"));
        if paused {
            f.kind = Kind::Note;
        }
        found.add(f.auto(
            Preset::CleanSlate,
            vec![Action::MoveAway { path: task }],
            "The task has no instructions on this Mac. Also delete it in the ChatGPT app.",
        ));
    }
}

/// The background service of `codex remote-control`.
fn remote_control(env: &Env, found: &mut Found) {
    let file = env.codex_home.join("app-server-daemon/settings.json");
    let Some(v) = found.json(env, &file) else { return };
    for key in ["remoteControlEnabled", "remote_control_enabled"] {
        if v.get(key).and_then(serde_json::Value::as_bool) == Some(true) {
            found.add(
                Finding::grant(Area::Connections, "Remote control", "Remote control in the background")
                    .apps(&[App::ChatGpt])
                    .summary("A background service lets you control Codex on this Mac from your phone or from another computer.")
                    .access(&[Access::RunCommands])
                    .reach(Reach::Account)
                    .risk(Risk::Medium)
                    .scope("Your account")
                    .source(env.source(&file, Some(key)))
                    .auto(
                        Preset::Access,
                        vec![Action::SetValue { file: file.clone(), path: keys(&[key]), value: false.into() }],
                        "The service starts without remote control. If it runs now, also run “codex remote-control stop” in Terminal.",
                    ),
            );
        }
    }
}

fn sign_ins(env: &Env, found: &mut Found) {
    let home = &env.codex_home;
    for (name, title, summary, risk, effect) in [
        (
            "auth.json",
            "ChatGPT sign-in as text",
            "This file contains your sign-in or your API key as text. All programs that you start can read it.",
            Risk::High,
            "The ChatGPT app and Codex sign out.",
        ),
        (
            ".credentials.json",
            "Sign-ins of MCP servers as text",
            "This file contains the sign-ins of your MCP servers as text. All programs that you start can read it.",
            Risk::High,
            "Codex signs out of its MCP servers.",
        ),
        (
            "secrets",
            "Encrypted keys",
            "Codex keeps encrypted keys and sign-ins here.",
            Risk::Low,
            "Codex cannot use these keys.",
        ),
    ] {
        let file = home.join(name);
        if file.exists() {
            found.add(
                Finding::grant(Area::SignIns, "ChatGPT accounts", title)
                    .apps(&[App::ChatGpt])
                    .summary(summary)
                    .access(&[Access::UseAccounts])
                    .risk(risk)
                    .source(env.source(&file, None))
                    .auto(Preset::CleanSlate, vec![Action::MoveAway { path: file }], effect),
            );
        }
    }
}

/// Notes from the recorded work of the user.
/// Reference: https://learn.chatgpt.com/docs/computer-history
fn computer_history(env: &Env, found: &mut Found) {
    let dir = env.codex_home.join("memories/extensions/skysight");
    if list(&dir).is_empty() {
        return;
    }
    found.add(
        Finding::grant(Area::History, "ChatGPT app", "Computer History")
            .apps(&[App::ChatGpt])
            .summary("ChatGPT made these notes from your clicks, your typing and the text in your apps.")
            .access(&[Access::SeeScreen, Access::PersonalData, Access::KeepData])
            .reach(Reach::Mac)
            .risk(Risk::High)
            .scope("ChatGPT app")
            .source(env.source(&dir, None))
            .auto(
                Preset::CleanSlate,
                vec![Action::MoveAway { path: dir }],
                "ChatGPT does not have these notes. To stop new ones, turn Computer History off in the settings of the ChatGPT app.",
            ),
    );
}

/// The plug-in that lets ChatGPT unlock this Mac.
/// Reference: https://learn.chatgpt.com/docs/computer-use#locked-use
pub fn locked_use_plugin(env: &Env) -> Option<std::path::PathBuf> {
    let plugins = env.root.join("Library/Security/SecurityAgentPlugins");
    list(&plugins).into_iter().find(|n| n.starts_with("CodexComputerUse")).map(|n| plugins.join(n))
}

fn locked_use(env: &Env, found: &mut Found) {
    let Some(plugin) = locked_use_plugin(env) else { return };
    // The app must never delete this file. macOS uses it when you sign in, and
    // without it the Mac can refuse to unlock.
    found.add(
        Finding::grant(Area::Mac, "Computer use", "ChatGPT can unlock this Mac")
            .apps(&[App::ChatGpt])
            .summary("Locked Use is on. For a task, ChatGPT can unlock this Mac while you are not there.")
            .access(&[Access::ControlMac, Access::SeeScreen])
            .reach(Reach::Mac)
            .risk(Risk::High)
            .scope("This Mac")
            .source(env.source(&plugin, None))
            .detail("Caution", "Do not delete this file. If macOS cannot find it, you possibly cannot unlock this Mac.")
            .manual("Open the ChatGPT app. Go to Settings > Computer Use and turn Locked Use off. Do this before you remove the ChatGPT app.", None),
    );
}
