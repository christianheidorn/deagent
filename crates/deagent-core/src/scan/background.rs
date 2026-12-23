//! Finds jobs that start an assistant without you.

use super::{count, list, Found};
use crate::env::Env;
use crate::model::*;
use crate::secrets;

/// The assistants that a text names.
fn about(text: &str) -> Vec<App> {
    let mut t = text.to_lowercase();
    // This app and its old name are not an assistant.
    for own in ["claude-cleaner", "claudecleaner", "claude cleaner"] {
        t = t.replace(own, "");
    }
    [(App::Claude, &["claude", "anthropic"][..]), (App::ChatGpt, &["codex", "openai", "chatgpt"])]
        .into_iter()
        .filter(|(_, words)| words.iter().any(|w| t.contains(w)))
        .map(|(app, _)| app)
        .collect()
}

pub fn scan(env: &Env, found: &mut Found) {
    launch_agents(env, found);
    crontab(env, found);
    scheduled_tasks(env, found);
    shell_profiles(env, found);
}

fn launch_agents(env: &Env, found: &mut Found) {
    for (dir, yours) in [
        (env.home.join("Library/LaunchAgents"), true),
        (env.root.join("Library/LaunchAgents"), false),
        (env.root.join("Library/LaunchDaemons"), false),
    ] {
        for name in list(&dir).into_iter().filter(|n| n.ends_with(".plist")) {
            let file = dir.join(&name);
            let Ok(job) = plist::Value::from_file(&file) else { continue };
            let Some(job) = job.as_dictionary() else { continue };
            let string = |k: &str| job.get(k).and_then(|v| v.as_string()).unwrap_or("").to_string();
            let label = string("Label");
            let args: Vec<String> = job
                .get("ProgramArguments")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_string().map(str::to_string))
                .collect();
            let command =
                if args.is_empty() { string("Program") } else { secrets::clean_args(args.iter().map(String::as_str)) };
            let apps = about(&format!("{label} {command}"));
            if apps.is_empty() {
                continue;
            }
            let title = if label.is_empty() { name.clone() } else { label.clone() };
            let f = Finding::grant(Area::Automation, "Background jobs", title)
                .apps(&apps)
                .summary(format!(
                    "macOS starts this job automatically. The job uses {}.",
                    apps.iter().map(|a| a.name()).collect::<Vec<_>>().join(" and ")
                ))
                .access(&[Access::RunCommands])
                .reach(if yours { Reach::Account } else { Reach::Mac })
                .risk(if yours { Risk::Medium } else { Risk::High })
                .scope(if yours { "Your account" } else { "This Mac" })
                .source(env.source(&file, None))
                .detail("Command", command);
            found.add(if yours {
                f.auto(
                    Preset::CleanSlate,
                    vec![Action::StopAgent { label, plist: file.clone() }, Action::MoveAway { path: file }],
                    "macOS stops this job and does not start it again.",
                )
            } else {
                f.manual("An administrator installed this job. An administrator must remove it.", None)
            });
        }
    }
}

fn crontab(env: &Env, found: &mut Found) {
    let Ok(out) = env.runner.run("/usr/bin/crontab", &["-l"]) else { return };
    for line in out.stdout.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        let apps = about(line);
        if apps.is_empty() {
            continue;
        }
        found.add(
            Finding::grant(Area::Automation, "Background jobs", secrets::clean_command(line))
                .apps(&apps)
                .summary("The cron table of your account starts this command on a schedule.")
                .access(&[Access::RunCommands])
                .reach(Reach::Account)
                .risk(Risk::Medium)
                .scope("Your account")
                .manual("Run “crontab -e” in Terminal and remove this line.", None),
        );
    }
}

fn scheduled_tasks(env: &Env, found: &mut Found) {
    let dir = env.config_dir.join("scheduled-tasks");
    for name in list(&dir) {
        let task = dir.join(&name);
        if !task.join("SKILL.md").exists() {
            continue;
        }
        found.add(
            Finding::grant(Area::Automation, "Scheduled tasks", name)
                .summary("The Claude app can run this task on a schedule, without you.")
                .access(&[Access::RunCommands, Access::ReadFiles, Access::ChangeFiles])
                .reach(Reach::Account)
                .risk(Risk::Medium)
                .scope("Claude app")
                .source(env.source(&task, None))
                .auto(
                    Preset::CleanSlate,
                    vec![Action::MoveAway { path: task }],
                    "The task has no instructions, so it cannot run. Also delete it in the Claude app.",
                ),
        );
    }
}

/// Shell profiles can start an assistant with fewer limits.
fn shell_profiles(env: &Env, found: &mut Found) {
    let present = super::present(env);
    for name in [".zshrc", ".zprofile", ".zshenv", ".bashrc", ".bash_profile", ".profile", ".config/fish/config.fish"] {
        let file = env.home.join(name);
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let at = format!("line {}", i + 1);
            let has = |words: &[&str]| words.iter().any(|w| line.contains(w));
            let bypass = if has(&["--dangerously-skip-permissions", "bypassPermissions"]) {
                Some((App::Claude, format!("Bypass mode in {name}")))
            } else if line.contains("codex")
                && has(&["--yolo", "--dangerously-bypass-approvals-and-sandbox", "danger-full-access"])
            {
                Some((App::ChatGpt, format!("Full access in {name}")))
            } else {
                None
            };
            if let Some((app, title)) = bypass {
                found.add(
                    Finding::grant(Area::Commands, "Permission mode", title)
                        .apps(&[app])
                        .summary(format!(
                            "Your terminal starts {} without questions about commands and file changes.",
                            app.coder()
                        ))
                        .access(&[Access::ReadFiles, Access::ChangeFiles, Access::RunCommands])
                        .reach(Reach::Account)
                        .risk(Risk::High)
                        .source(env.source(&file, Some(&at)))
                        .detail("Line", secrets::clean_command(line))
                        .manual(
                            format!("This app does not change your terminal settings. Open {name} and remove {at}."),
                            None,
                        ),
                );
            }
            for (app, key) in [
                (App::Claude, "ANTHROPIC_API_KEY"),
                (App::Claude, "ANTHROPIC_AUTH_TOKEN"),
                (App::Claude, "CLAUDE_CODE_OAUTH_TOKEN"),
                (App::ChatGpt, "OPENAI_API_KEY"),
                (App::ChatGpt, "CODEX_API_KEY"),
            ] {
                // Many other programs use the keys of OpenAI.
                if app == App::ChatGpt && !present.contains(&app) {
                    continue;
                }
                if line.contains(&format!("{key}=")) || line.contains(&format!("set -gx {key} ")) {
                    found.add(
                        Finding::grant(Area::SignIns, "Keys in terminal settings", key)
                            .apps(&[app])
                            .summary("Your terminal gives this key to all programs that you start.")
                            .access(&[Access::UseAccounts])
                            .risk(Risk::High)
                            .source(env.source(&file, Some(&at)))
                            .detail("Value", "The app does not show or save the value.")
                            .manual(
                                format!(
                                    "This app does not change your terminal settings. Open {name} and remove {at}."
                                ),
                                None,
                            ),
                    );
                }
            }
        }
    }
    let tasks = list(&env.config_dir.join("workflows")).len();
    if tasks > 0 {
        let dir = env.config_dir.join("workflows");
        found.add(
            Finding::grant(Area::Automation, "Workflows", count(tasks, "workflow"))
                .summary("Claude Code can start many agents with these scripts.")
                .access(&[Access::RunCommands])
                .reach(Reach::Account)
                .risk(Risk::Low)
                .source(env.source(&dir, None))
                .auto(
                    Preset::CleanSlate,
                    vec![Action::MoveAway { path: dir }],
                    "Claude Code does not have these workflows.",
                ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_names_an_assistant() {
        assert_eq!(about("com.example.claude-report"), [App::Claude]);
        assert_eq!(about("/opt/homebrew/bin/codex exec x"), [App::ChatGpt]);
        assert_eq!(about("ask-openai-and-Anthropic.sh"), [App::Claude, App::ChatGpt]);
        assert!(about("/Applications/Claude Cleaner.app com.heidorn.deagent").is_empty());
        assert!(about("com.example.backup").is_empty());
    }
}
