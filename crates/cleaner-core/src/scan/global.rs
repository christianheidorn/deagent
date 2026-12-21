//! Reads the global state of Claude Code (`~/.claude.json`): trusted folders,
//! approvals and MCP servers.

use super::{is_true, servers, some_names, strings, text, Found};
use crate::env::Env;
use crate::jsonfile::path as keys;
use crate::model::*;
use crate::{rules, secrets};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Gives the project folders that Claude Code knows.
pub fn scan(env: &Env, found: &mut Found) -> Vec<PathBuf> {
    let mut known = Vec::new();
    for file in env.global_files() {
        let Some(v) = found.json(env, &file) else { continue };
        known.extend(scan_value(env, &file, &v, found));
    }
    known.sort();
    known.dedup();
    known
}

fn scan_value(env: &Env, file: &Path, v: &Value, found: &mut Found) -> Vec<PathBuf> {
    let remove = |path: &[&str]| Action::RemoveKey { file: file.to_path_buf(), path: keys(path) };
    for (name, entry) in v.get("mcpServers").and_then(Value::as_object).into_iter().flatten() {
        found.add(servers::explain(App::Claude, name, entry).source(env.source(file, Some("mcpServers"))).auto(
            Preset::Access,
            vec![remove(&["mcpServers", name])],
            "Claude Code does not start or use this server.",
        ));
    }
    let mut known = Vec::new();
    for (dir, project) in v.get("projects").and_then(Value::as_object).into_iter().flatten() {
        let path = PathBuf::from(dir);
        scan_project(env, file, dir, &path, project, found);
        known.push(path);
    }
    if is_true(v, "claudeInChromeDefaultEnabled") {
        found.add(
            Finding::grant(Area::Browsers, "Browser control", "Browser control at start")
                .summary("Each new terminal session can control your browser.")
                .access(&[Access::UseNetwork, Access::UseAccounts, Access::SeeScreen])
                .reach(Reach::Account)
                .risk(Risk::High)
                .source(env.source(file, Some("claudeInChromeDefaultEnabled")))
                .auto(
                    Preset::Access,
                    vec![remove(&["claudeInChromeDefaultEnabled"])],
                    "Browser control starts only when you start it.",
                ),
        );
    }
    if is_true(v, "remoteControlAtStartup") {
        found.add(
            Finding::grant(Area::Connections, "Remote control", "Remote Control at start")
                .summary("You can control each new session from claude.ai and from your phone.")
                .access(&[Access::RunCommands])
                .reach(Reach::Account)
                .risk(Risk::Medium)
                .source(env.source(file, Some("remoteControlAtStartup")))
                .auto(
                    Preset::Access,
                    vec![remove(&["remoteControlAtStartup"])],
                    "Remote Control starts only when you start it.",
                ),
        );
    }
    let connectors: Vec<String> = strings(v.get("claudeAiMcpEverConnected")).map(str::to_string).collect();
    if !connectors.is_empty() {
        found.add(
            Finding::grant(
                Area::Connections,
                "Connectors",
                format!("Connectors of your Claude account ({})", connectors.len()),
            )
            .summary("Claude Code used these online services through your Claude account.")
            .access(&[Access::UseNetwork, Access::UseAccounts])
            .reach(Reach::Item)
            .risk(Risk::Medium)
            .source(env.source(file, Some("claudeAiMcpEverConnected")))
            .detail("Names", some_names(&connectors))
            .manual(
                "Your Claude account holds these connections, not this Mac. Disconnect them on claude.ai.",
                Some(("Open connector settings", "https://claude.ai/settings/connectors".into())),
            ),
        );
    }
    if let Some(account) = v.get("oauthAccount").filter(|a| a.is_object()) {
        found.add(
            Finding::grant(Area::SignIns, "Claude accounts", "Claude Code account details")
                .summary(
                    "Claude Code keeps the name and the plan of your account here. The sign-in key is in the Keychain.",
                )
                .access(&[Access::UseAccounts])
                .risk(Risk::Low)
                .source(env.source(file, Some("oauthAccount")))
                .detail("Account", text(account, "emailAddress").unwrap_or(""))
                .detail("Organization", text(account, "organizationName").unwrap_or(""))
                .auto(Preset::CleanSlate, vec![remove(&["oauthAccount"])], "Claude Code does not know your account."),
        );
    }
    if v.get("primaryApiKey").is_some_and(|k| !k.is_null()) {
        found.add(
            Finding::grant(Area::SignIns, "Claude accounts", "Claude API key as text")
                .summary("This file contains an API key as text. All programs that you start can read it.")
                .access(&[Access::UseAccounts])
                .risk(Risk::High)
                .source(env.source(file, Some("primaryApiKey")))
                .auto(
                    Preset::CleanSlate,
                    vec![remove(&["primaryApiKey"])],
                    "Claude Code cannot use this key. The key itself stays valid.",
                ),
        );
    }
    let approved =
        v.get("customApiKeyResponses").and_then(|r| r.get("approved")).and_then(Value::as_array).map_or(0, Vec::len);
    if approved > 0 {
        found.add(
            Finding::grant(Area::SignIns, "Claude accounts", "Approved API keys")
                .summary("Claude Code uses these API keys from your terminal without a question.")
                .access(&[Access::UseAccounts])
                .risk(Risk::Low)
                .source(env.source(file, Some("customApiKeyResponses.approved")))
                .detail("Number", approved.to_string())
                .auto(
                    Preset::Access,
                    vec![remove(&["customApiKeyResponses", "approved"])],
                    "Claude Code asks you before it uses an API key.",
                ),
        );
    }
    known
}

fn scan_project(env: &Env, file: &Path, dir: &str, path: &Path, project: &Value, found: &mut Found) {
    let shown = env.show(path);
    let scope = format!("Project {shown}");
    let remove = |path: &[&str]| Action::RemoveKey { file: file.to_path_buf(), path: keys(path) };
    let item = |key: &str, value: &str| Action::RemoveItem {
        file: file.to_path_buf(),
        path: keys(&["projects", dir, key]),
        value: value.into(),
    };
    if is_true(project, "hasTrustDialogAccepted") {
        let reach = env.folder_reach(path);
        let wide = reach >= Reach::Account;
        let mut f = Finding::grant(Area::Folders, "Trusted folders", shown.clone())
            .summary("You trust this folder. Claude Code can use the settings, hooks and servers in it.")
            .access(&[Access::ReadFiles, Access::RunCommands])
            .reach(reach)
            .risk(if wide { Risk::High } else { Risk::Low })
            .scope(scope.clone())
            .source(env.source(file, Some("hasTrustDialogAccepted")))
            .auto(
                Preset::Access,
                vec![Action::SetValue {
                    file: file.to_path_buf(),
                    path: keys(&["projects", dir, "hasTrustDialogAccepted"]),
                    value: json!(false),
                }],
                "Claude Code asks you again if you trust this folder.",
            );
        // A look at a protected folder makes macOS show a dialog.
        if !env.is_protected_by_macos(path) && !path.exists() {
            f = f.detail("Note", "This folder does not exist now. If you make it again, the trust applies again.");
        }
        found.add(f);
    }
    for rule in strings(project.get("allowedTools")) {
        let m = rules::explain(rule, env, path);
        found.add(
            Finding::grant(m.area, m.group, secrets::clean_command(rule))
                .summary(m.summary)
                .access(&m.access)
                .reach(m.reach)
                .risk(m.risk)
                .scope(scope.clone())
                .source(env.source(file, Some("allowedTools")))
                .auto(Preset::Access, vec![item("allowedTools", rule)], "Claude asks you before it does this."),
        );
    }
    for (name, entry) in project.get("mcpServers").and_then(Value::as_object).into_iter().flatten() {
        found.add(
            servers::explain(App::Claude, name, entry)
                .scope(scope.clone())
                .source(env.source(file, Some("mcpServers")))
                .auto(
                    Preset::Access,
                    vec![remove(&["projects", dir, "mcpServers", name])],
                    "Claude Code does not start or use this server.",
                ),
        );
    }
    for name in strings(project.get("enabledMcpjsonServers")) {
        found.add(
            Finding::grant(Area::Connections, "Server approvals", name)
                .summary("Claude Code starts the project server with this name without a question.")
                .access(&[Access::RunCommands, Access::UseNetwork])
                .reach(Reach::Project)
                .risk(Risk::Medium)
                .scope(scope.clone())
                .source(env.source(file, Some("enabledMcpjsonServers")))
                .auto(
                    Preset::Access,
                    vec![item("enabledMcpjsonServers", name)],
                    "Claude Code asks you before it starts this server.",
                ),
        );
    }
    if is_true(project, "hasClaudeMdExternalIncludesApproved") {
        found.add(
            Finding::grant(Area::Folders, "Files outside a project", shown)
                .summary("The CLAUDE.md file of this project can load files from outside the project.")
                .access(&[Access::ReadFiles])
                .reach(Reach::Project)
                .risk(Risk::Low)
                .scope(scope)
                .source(env.source(file, Some("hasClaudeMdExternalIncludesApproved")))
                .auto(
                    Preset::Access,
                    vec![
                        Action::SetValue {
                            file: file.to_path_buf(),
                            path: keys(&["projects", dir, "hasClaudeMdExternalIncludesApproved"]),
                            value: json!(false),
                        },
                        Action::SetValue {
                            file: file.to_path_buf(),
                            path: keys(&["projects", dir, "hasClaudeMdExternalIncludesWarningShown"]),
                            value: json!(false),
                        },
                    ],
                    "Claude Code asks you again before it loads these files.",
                ),
        );
    }
}
