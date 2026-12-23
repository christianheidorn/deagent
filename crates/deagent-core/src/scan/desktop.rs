//! Reads the settings of the Claude desktop app.

use super::{list, servers, text, Found};
use crate::env::Env;
use crate::jsonfile::path as keys;
use crate::model::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn config(env: &Env) -> PathBuf {
    env.desktop_dir().join("claude_desktop_config.json")
}

/// Finds all values in a nested value that look like full paths.
fn paths_in(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) if s.starts_with('/') || s.starts_with("~/") => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|v| paths_in(v, out)),
        Value::Object(o) => o.iter().for_each(|(k, v)| {
            if k.starts_with('/') {
                out.push(k.clone());
            }
            paths_in(v, out);
        }),
        _ => {}
    }
    out.dedup();
}

/// `false` for empty values, for example `[]`, `{}` and `false`.
fn has_content(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Array(a) => a.iter().any(has_content),
        Value::Object(o) => o.values().any(has_content),
        _ => true,
    }
}

struct Prefs<'a> {
    env: &'a Env,
    file: &'a Path,
    values: &'a Value,
}

impl Prefs<'_> {
    fn finish(&self, f: Finding, key: &str, actions: Vec<Action>, effect: &str) -> Finding {
        f.scope("Claude app").source(self.env.source(self.file, Some(&format!("preferences.{key}")))).auto(
            Preset::Access,
            actions,
            effect,
        )
    }

    fn remove(&self, key: &str) -> Vec<Action> {
        vec![Action::RemoveKey { file: self.file.to_path_buf(), path: keys(&["preferences", key]) }]
    }

    fn folders(&self, key: &str, group: &str, summary: &str, access: &[Access], found: &mut Found) {
        for dir in super::strings(self.values.get(key)) {
            let path = self.env.expand(dir, &self.env.home);
            let reach = self.env.folder_reach(&path);
            let f = Finding::grant(Area::Folders, group, self.env.show(&path))
                .summary(summary)
                .access(access)
                .reach(reach)
                .risk(if reach >= Reach::Account { Risk::High } else { Risk::Medium });
            found.add(self.finish(
                f,
                key,
                vec![Action::RemoveItem {
                    file: self.file.to_path_buf(),
                    path: keys(&["preferences", key]),
                    value: dir.into(),
                }],
                "The Claude app asks you before it uses this folder.",
            ));
        }
    }

    fn folder_grants(&self, key: &str, title: &str, found: &mut Found) {
        let Some(v) = self.values.get(key).filter(|v| has_content(v)) else { return };
        let mut dirs = Vec::new();
        paths_in(v, &mut dirs);
        let reach = dirs
            .iter()
            .map(|d| self.env.folder_reach(&self.env.expand(d, &self.env.home)))
            .max()
            .unwrap_or(Reach::Project);
        let shown: Vec<String> = dirs.iter().map(|d| self.env.show(Path::new(d))).collect();
        let f = Finding::grant(Area::Folders, "Folders in the Claude app", title)
            .summary("The Claude app can use these folders without a new question.")
            .access(&[Access::ReadFiles, Access::ChangeFiles])
            .reach(reach)
            .risk(if reach >= Reach::Account { Risk::High } else { Risk::Medium })
            .detail("Folders", shown.join("\n"));
        found.add(self.finish(f, key, self.remove(key), "The Claude app asks you before it uses a folder."));
    }

    #[allow(clippy::too_many_arguments)]
    fn switch(
        &self,
        key: &str,
        area: Area,
        group: &str,
        title: &str,
        summary: &str,
        access: &[Access],
        reach: Reach,
        risk: Risk,
        effect: &str,
        found: &mut Found,
    ) {
        if self.values.get(key).is_some_and(has_content) {
            let f = Finding::grant(area, group, title).summary(summary).access(access).reach(reach).risk(risk);
            found.add(self.finish(f, key, self.remove(key), effect));
        }
    }
}

fn with_prefs(env: &Env, found: &mut Found, run: impl FnOnce(&Prefs, &mut Found)) {
    let file = config(env);
    // `scan` records a gap for this file, so this function does not.
    let Ok(Some(v)) = crate::jsonfile::read(&file) else { return };
    if let Some(values) = v.get("preferences") {
        run(&Prefs { env, file: &file, values }, found);
    }
}

pub fn scan(env: &Env, found: &mut Found) {
    let file = config(env);
    if let Some(v) = found.json(env, &file) {
        for (name, entry) in v.get("mcpServers").and_then(Value::as_object).into_iter().flatten() {
            found.add(
                servers::explain(App::Claude, name, entry)
                    .scope("Claude app")
                    .source(env.source(&file, Some("mcpServers")))
                    .auto(
                        Preset::Access,
                        vec![Action::RemoveKey { file: file.clone(), path: keys(&["mcpServers", name]) }],
                        "The Claude app does not start or use this server.",
                    ),
            );
        }
    }
    with_prefs(env, found, preferences);
    extensions(env, found);
}

fn preferences(p: &Prefs, found: &mut Found) {
    use Access::*;
    const FILES: &[Access] = &[ReadFiles, ChangeFiles];
    const GROUP: &str = "Folders in the Claude app";
    p.folders(
        "localAgentModeTrustedFolders",
        GROUP,
        "You trust this folder in Cowork. Claude can read and change its files.",
        FILES,
        found,
    );
    p.folders(
        "dispatchTrustedCodeWorkspaces",
        GROUP,
        "Claude can start coding tasks in this folder from your phone.",
        &[ReadFiles, ChangeFiles, RunCommands],
        found,
    );
    p.folders(
        "remoteFolderConsentMemory",
        GROUP,
        "Remote sessions can read and change files in this folder.",
        FILES,
        found,
    );
    p.folders(
        "remoteFolderConsentMemoryReadOnly",
        GROUP,
        "Remote sessions can read files in this folder.",
        &[ReadFiles],
        found,
    );
    p.folders("remoteFolderConsentFromSettings", GROUP, "Remote sessions can use this folder.", FILES, found);
    p.folders(
        "remoteControlPinnedFolders",
        GROUP,
        "Remote Control is available for this folder.",
        &[ReadFiles, ChangeFiles, RunCommands],
        found,
    );
    p.folder_grants("remoteSessionFolderGrants", "Folders for remote sessions", found);
    p.folder_grants("remoteChatFolderGrants", "Folders for remote chats", found);
    p.folder_grants("routineFolderGrants", "Folders for scheduled tasks", found);

    for key in ["bypassPermissionsModeEnabled", "bypassPermissionsOptInByAccount"] {
        p.switch(
            key,
            Area::Commands,
            "Permission mode",
            if key.ends_with("Enabled") {
                "Bypass mode is available in the Claude app"
            } else {
                "Bypass mode is on for an account"
            },
            "Sessions in the Claude app can run without questions about commands and file changes.",
            &[ReadFiles, ChangeFiles, RunCommands],
            Reach::Account,
            Risk::High,
            "Bypass mode is not available until you turn it on again.",
            found,
        );
    }
    p.switch(
        "ccRemoteControlDefaultEnabled",
        Area::Connections,
        "Remote control",
        "Remote Control for new sessions",
        "You can control each new session of the Claude app from claude.ai and from your phone.",
        &[RunCommands],
        Reach::Account,
        Risk::Medium,
        "Remote Control starts only when you start it.",
        found,
    );
    p.switch(
        "ccSshHostToolGrants",
        Area::Connections,
        "Other computers",
        "Tools on other computers",
        "Claude can use tools on these SSH computers without a question.",
        &[RunCommands, UseNetwork],
        Reach::Item,
        Risk::Medium,
        "The Claude app asks you before it uses these tools.",
        found,
    );
    p.switch(
        "allowAllBrowserActions",
        Area::Browsers,
        "Browser control",
        "All browser actions without a question",
        "Claude can click and type on all websites in your browser without a question.",
        &[UseNetwork, UseAccounts, ControlMac],
        Reach::Account,
        Risk::High,
        "Claude asks you before it uses a website.",
        found,
    );
    for (key, title, risk) in [
        ("launchPreviewAllowedOrigins", "Websites in the Claude browser", Risk::Low),
        ("launchPreviewPrivateNetworkTrustedOrigins", "Trusted sites on your network", Risk::Medium),
        ("launchPreviewPrivateNetworkReadOrigins", "Sites on your network that Claude can read", Risk::Medium),
        ("launchPreviewLocalNetworkAccessOrigins", "Sites that can use your local network", Risk::Medium),
    ] {
        let sites: Vec<&str> = super::strings(p.values.get(key)).collect();
        if !sites.is_empty() {
            let f = Finding::grant(Area::Browsers, "Allowed websites", title)
                .summary("Claude can use these websites without a question.")
                .access(&[UseNetwork])
                .risk(risk)
                .detail("Websites", sites.join("\n"));
            found.add(p.finish(f, key, p.remove(key), "Claude asks you before it uses these websites."));
        }
    }
    for (key, title) in [
        ("claudeIosSimulatorAccessEnabled", "iOS Simulator"),
        ("claudeAndroidEmulatorAccessEnabled", "Android Emulator"),
    ] {
        p.switch(
            key,
            Area::Commands,
            "Simulators",
            title,
            "Claude can see and control simulated devices on this Mac.",
            &[ControlMac, SeeScreen],
            Reach::Item,
            Risk::Low,
            "Claude asks you before it uses the simulator.",
            found,
        );
    }
}

pub fn scan_computer_use(env: &Env, found: &mut Found) {
    with_prefs(env, found, |p, found| {
        for (key, title) in [
            ("chicagoEnabled", "Computer use is on"),
            ("chicagoChoiceByOrgAccount", "Computer use is on for an account"),
        ] {
            let on = match key {
                "chicagoEnabled" => p.values.get(key).and_then(Value::as_bool) == Some(true),
                _ => p
                    .values
                    .get(key)
                    .and_then(Value::as_object)
                    .is_some_and(|m| m.values().any(|c| super::is_true(c, "enabled"))),
            };
            if on {
                let f = Finding::grant(Area::Mac, "Computer use", title)
                    .summary("Claude can see your screen, click and type in the apps that you permit.")
                    .access(&[Access::ControlMac, Access::SeeScreen])
                    .reach(Reach::Mac)
                    .risk(Risk::High);
                found.add(p.finish(
                    f,
                    key,
                    p.remove(key),
                    "Claude cannot control your screen until you turn it on again.",
                ));
            }
        }
        let key = "chicagoAlwaysAllowedApps";
        let apps: Vec<String> = p
            .values
            .get(key)
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|m| m.values())
            .filter_map(Value::as_array)
            .flatten()
            .filter_map(|a| text(a, "displayName").or_else(|| text(a, "bundleId")))
            .map(str::to_string)
            .collect();
        if !apps.is_empty() {
            let f = Finding::grant(Area::Mac, "Computer use", format!("Apps without a question ({})", apps.len()))
                .summary("Claude can control these apps without a question.")
                .access(&[Access::ControlMac, Access::SeeScreen])
                .reach(Reach::Account)
                .risk(Risk::High)
                .detail("Apps", apps.join("\n"));
            found.add(p.finish(f, key, p.remove(key), "Claude asks you before it controls an app."));
        }
    });
}

fn extensions(env: &Env, found: &mut Found) {
    let base = env.desktop_dir();
    for id in list(&base.join("Claude Extensions")) {
        let dir = base.join("Claude Extensions").join(&id);
        let Ok(Some(manifest)) = crate::jsonfile::read(&dir.join("manifest.json")) else { continue };
        let settings_file = base.join("Claude Extensions Settings").join(format!("{id}.json"));
        let settings = found.json(env, &settings_file).unwrap_or(Value::Null);
        let on = settings.get("isEnabled").and_then(Value::as_bool) != Some(false);
        let name = text(&manifest, "display_name").or_else(|| text(&manifest, "name")).unwrap_or(&id);
        let mut dirs = Vec::new();
        if let Some(c) = settings.get("userConfig") {
            paths_in(c, &mut dirs);
        }
        let reach = dirs.iter().map(|d| env.folder_reach(&env.expand(d, &env.home))).max().unwrap_or(Reach::Account);
        let shown: Vec<String> = dirs.iter().map(|d| env.show(&env.expand(d, &env.home))).collect();
        let f = if on {
            Finding::grant(Area::Extensions, "Desktop extensions", name)
        } else {
            Finding::note(Area::Extensions, "Desktop extensions", name)
        };
        let f = f
            .summary(if on {
                "The Claude app starts this program on your Mac. The program has your rights."
            } else {
                "This extension is installed, but it is off."
            })
            .access(&[Access::RunCommands])
            .reach(reach)
            .risk(if reach == Reach::Mac { Risk::High } else { Risk::Medium })
            .scope("Claude app")
            .detail("Version", text(&manifest, "version").unwrap_or(""))
            .detail("Folders", shown.join("\n"))
            .source(env.source(&dir, None));
        let actions = if settings.is_object() {
            vec![Action::SetValue { file: settings_file, path: keys(&["isEnabled"]), value: json!(false) }]
        } else {
            vec![Action::MoveAway { path: dir }]
        };
        found.add(if on {
            f.auto(Preset::Access, actions, "The extension is off. You can turn it on again in the Claude app.")
        } else {
            f.manual("The extension is off. Remove it in the settings of the Claude app if you do not need it.", None)
        });
    }
}
