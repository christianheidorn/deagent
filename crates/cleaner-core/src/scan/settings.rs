//! Reads Claude Code settings files.
//! Reference: https://code.claude.com/docs/en/settings-reference

use super::layer::{Layer, Owner};
use super::{count, is_true, some_names, strings, text, Found};
use crate::env::Env;
use crate::model::*;
use crate::{rules, secrets};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;

pub fn scan_user(env: &Env, found: &mut Found) {
    let file = env.config_dir.join("settings.json");
    scan_file(env, &file, Owner::User, "All projects", &env.home, found);
}

pub fn scan_managed(env: &Env, found: &mut Found) {
    let dir = env.root.join("Library/Application Support/ClaudeCode");
    let mut files = vec![dir.join("managed-settings.json")];
    for name in super::list(&dir.join("managed-settings.d")) {
        files.push(dir.join("managed-settings.d").join(name));
    }
    for file in files {
        scan_file(env, &file, Owner::Managed, "Your organization", &env.home, found);
    }
    let managed = env.root.join("Library/Managed Preferences");
    for profile in
        [managed.join("com.anthropic.claudecode.plist"), managed.join(&env.user).join("com.anthropic.claudecode.plist")]
    {
        if let Ok(value) = plist::from_file::<_, Value>(&profile) {
            scan_value(env, &profile, Owner::Managed, "Your organization", &env.home, &value, found);
        }
    }
}

pub fn scan_file(env: &Env, file: &Path, owner: Owner, scope: &str, base: &Path, found: &mut Found) {
    if let Some(value) = found.json(env, file) {
        scan_value(env, file, owner, scope, base, &value, found);
    }
}

fn scan_value(env: &Env, file: &Path, owner: Owner, scope: &str, base: &Path, v: &Value, found: &mut Found) {
    let layer = Layer { app: App::Claude, env, file, owner, scope, base };
    layer.permissions(v, found);
    layer.sandbox(v, found);
    layer.hooks(v.get("hooks"), found);
    layer.helpers(v, found);
    layer.variables(v, found);
    layer.servers(v, found);
    layer.plugins(v, found);
    layer.switches(v, found);
}

impl Layer<'_> {
    fn permissions(&self, v: &Value, found: &mut Found) {
        let Some(p) = v.get("permissions") else { return };
        let mut seen = HashSet::new();
        for rule in strings(p.get("allow")).filter(|r| seen.insert(*r)) {
            let m = rules::explain(rule, self.env, self.base);
            let f = Finding::grant(m.area, m.group, secrets::clean_command(rule))
                .summary(m.summary)
                .access(&m.access)
                .reach(m.reach)
                .risk(m.risk);
            found.add(self.finish(
                f,
                "permissions.allow",
                Preset::Access,
                vec![self.item(&["permissions", "allow"], rule)],
                "Claude asks you before it does this.",
            ));
        }
        for dir in strings(p.get("additionalDirectories")) {
            let full = self.env.expand(dir, self.base);
            let reach = self.env.folder_reach(&full);
            let f = Finding::grant(Area::Folders, "Extra folders", self.env.show(&full))
                .summary("Claude can use this folder in addition to the project folder.")
                .access(&[Access::ReadFiles, Access::ChangeFiles])
                .reach(reach)
                .risk(if reach >= Reach::Account { Risk::High } else { Risk::Medium });
            found.add(self.finish(
                f,
                "permissions.additionalDirectories",
                Preset::Access,
                vec![self.item(&["permissions", "additionalDirectories"], dir)],
                "Claude can use only the project folder.",
            ));
        }
        for (list, title, summary) in [
            ("deny", "blocked action", "Claude cannot do these actions."),
            ("ask", "action with a question", "Claude always asks you before these actions."),
        ] {
            let items: Vec<String> = strings(p.get(list)).map(secrets::clean_command).collect();
            if !items.is_empty() {
                let title = match list {
                    "deny" => count(items.len(), title),
                    _ if items.len() == 1 => "1 action with a question".to_string(),
                    _ => format!("{} actions with a question", items.len()),
                };
                found.add(
                    self.protect(Area::Commands, "Limits", title, &format!("permissions.{list}"), summary.into())
                        .detail("Rules", items.join("\n")),
                );
            }
        }
        self.mode(p, found);
        for (key, title) in [
            ("disableBypassPermissionsMode", "Bypass mode is not available"),
            ("disableAutoMode", "Auto mode is not available"),
        ] {
            if text(p, key) == Some("disable") {
                found.add(self.protect(
                    Area::Commands,
                    "Limits",
                    title.into(),
                    &format!("permissions.{key}"),
                    "Claude cannot start in this mode.".into(),
                ));
            }
        }
        for (key, title) in [
            ("blockReadsOutsideWorkingDirectories", "No reads outside the project folder"),
            ("blockWritesOutsideWorkingDirectories", "No changes outside the project folder"),
            ("denyInsteadOfPrompting", "Claude refuses instead of a question"),
        ] {
            if is_true(p, key) {
                found.add(self.protect(
                    Area::Folders,
                    "Limits",
                    title.into(),
                    &format!("permissions.{key}"),
                    "This setting keeps Claude in the project folder.".into(),
                ));
            }
        }
    }

    fn mode(&self, p: &Value, found: &mut Found) {
        let Some(mode) = text(p, "defaultMode") else { return };
        // Project files cannot start these two modes.
        let works = !matches!(self.owner, Owner::Local | Owner::Shared);
        let (title, summary, risk) = match mode {
            "bypassPermissions" => {
                ("Bypass mode at start", "New sessions do not ask you before commands and file changes.", Risk::High)
            }
            "auto" => (
                "Auto mode at start",
                "New sessions do not ask you. A second model examines each action.",
                Risk::Medium,
            ),
            "acceptEdits" => (
                "Automatic file changes at start",
                "New sessions change files in the project folder without a question.",
                Risk::Medium,
            ),
            _ => return,
        };
        let strong = mode != "acceptEdits";
        let mut f = Finding::grant(Area::Commands, "Permission mode", title)
            .summary(summary)
            .access(if strong {
                &[Access::ReadFiles, Access::ChangeFiles, Access::RunCommands]
            } else {
                &[Access::ReadFiles, Access::ChangeFiles]
            })
            .reach(if strong { Reach::Account } else { Reach::Project })
            .risk(risk);
        if strong && !works {
            f = f
                .risk(Risk::Low)
                .reach(Reach::Project)
                .detail("Note", "Claude Code ignores this mode in project files.");
        }
        found.add(self.finish(
            f,
            "permissions.defaultMode",
            Preset::Access,
            vec![self.key(&["permissions", "defaultMode"])],
            "New sessions start in the standard mode.",
        ));
    }

    fn sandbox(&self, v: &Value, found: &mut Found) {
        let Some(s) = v.get("sandbox") else { return };
        if is_true(s, "enabled") {
            found.add(self.protect(
                Area::Commands,
                "Limits",
                "The command sandbox is on".into(),
                "sandbox.enabled",
                "Commands can only use the folders and websites in the sandbox settings.".into(),
            ));
        }
        for (part, key, title) in [
            ("filesystem", "denyRead", "folder that commands cannot read"),
            ("filesystem", "denyWrite", "folder that commands cannot change"),
            ("network", "deniedDomains", "website that commands cannot use"),
        ] {
            let items: Vec<String> = strings(s.get(part).and_then(|p| p.get(key))).map(str::to_string).collect();
            if !items.is_empty() {
                let title = if items.len() == 1 {
                    format!("1 {title}")
                } else {
                    let (noun, rest) = title.split_once(' ').unwrap_or((title, ""));
                    format!("{} {noun}s {rest}", items.len())
                };
                found.add(
                    self.protect(
                        Area::Folders,
                        "Limits",
                        title,
                        &format!("sandbox.{part}.{key}"),
                        "The sandbox applies this limit.".into(),
                    )
                    .detail("Items", items.join("\n")),
                );
            }
        }
        for (key, change) in [("allowWrite", true), ("allowRead", false)] {
            for dir in strings(s.get("filesystem").and_then(|f| f.get(key))) {
                let full = self.env.expand(dir.trim_end_matches("/**").trim_end_matches("/*"), self.base);
                let reach = self.env.folder_reach(&full);
                let f = Finding::grant(Area::Folders, "Sandbox exceptions", dir)
                    .summary(if change {
                        "Commands in the sandbox can change files here."
                    } else {
                        "Commands in the sandbox can read files here, although a limit blocks the folder around it."
                    })
                    .access(if change { &[Access::ReadFiles, Access::ChangeFiles] } else { &[Access::ReadFiles] })
                    .reach(reach)
                    .risk(match (reach, change) {
                        (Reach::Mac | Reach::Account, _) => Risk::High,
                        (_, true) => Risk::Medium,
                        _ => Risk::Low,
                    });
                found.add(self.finish(
                    f,
                    &format!("sandbox.filesystem.{key}"),
                    Preset::Access,
                    vec![self.item(&["sandbox", "filesystem", key], dir)],
                    "The sandbox limit applies here again.",
                ));
            }
        }
        for (path, summary, risk) in [
            (&["excludedCommands"][..], "This command runs outside the sandbox.", Risk::Medium),
            (&["network", "allowedDomains"], "Commands in the sandbox can use this website.", Risk::Low),
            (
                &["network", "allowUnixSockets"],
                "Commands in the sandbox can speak to this local service.",
                Risk::Medium,
            ),
            (&["network", "allowMachLookup"], "Commands in the sandbox can speak to this macOS service.", Risk::Low),
        ] {
            let list = path.iter().try_fold(s, |v, k| v.get(*k));
            for item in strings(list) {
                let mut full = vec!["sandbox"];
                full.extend(path);
                let wide = item == "*";
                let f = Finding::grant(Area::Commands, "Sandbox exceptions", item)
                    .summary(summary)
                    .access(&[if path[0] == "network" { Access::UseNetwork } else { Access::RunCommands }])
                    .reach(if wide { Reach::Account } else { Reach::Item })
                    .risk(if wide { Risk::High } else { risk });
                found.add(self.finish(
                    f,
                    &full.join("."),
                    Preset::Access,
                    vec![self.item(&full, item)],
                    "The sandbox limit applies here again.",
                ));
            }
        }
        for (path, title, summary, risk) in [
            (
                &["filesystem", "disabled"][..],
                "The sandbox does not protect files",
                "Commands can read and change all your files.",
                Risk::High,
            ),
            (
                &["network", "allowAllUnixSockets"],
                "All local services",
                "Commands in the sandbox can speak to all local services.",
                Risk::Medium,
            ),
            (
                &["network", "allowLocalBinding"],
                "Local network ports",
                "Commands in the sandbox can open local network ports.",
                Risk::Low,
            ),
            (
                &["allowAppleEvents"],
                "Control of other apps",
                "Commands in the sandbox can open and control other apps.",
                Risk::High,
            ),
            (
                &["enableWeakerNestedSandbox"],
                "Weaker sandbox in containers",
                "The sandbox has less protection in containers.",
                Risk::Medium,
            ),
            (
                &["enableWeakerNetworkIsolation"],
                "Weaker network limits",
                "The sandbox has less network protection.",
                Risk::Medium,
            ),
        ] {
            if path.iter().try_fold(s, |v, k| v.get(*k)).and_then(Value::as_bool) != Some(true) {
                continue;
            }
            let mut full = vec!["sandbox"];
            full.extend(path);
            let f = Finding::grant(Area::Commands, "Sandbox exceptions", title)
                .summary(summary)
                .access(&[if path[0] == "network" { Access::UseNetwork } else { Access::RunCommands }])
                .reach(if risk == Risk::High { Reach::Account } else { Reach::Item })
                .risk(risk);
            found.add(self.finish(
                f,
                &full.join("."),
                Preset::Access,
                vec![self.key(&full)],
                "The sandbox uses its standard protection.",
            ));
        }
    }

    fn helpers(&self, v: &Value, found: &mut Found) {
        for (key, title) in [
            ("statusLine", "Status line command"),
            ("fileSuggestion", "File suggestion command"),
            ("apiKeyHelper", "API key command"),
            ("customHeadersHelper", "Request header command"),
            ("awsAuthRefresh", "AWS sign-in command"),
            ("awsCredentialExport", "AWS key command"),
            ("gcpAuthRefresh", "Google Cloud sign-in command"),
            ("otelHeadersHelper", "Telemetry header command"),
            ("processWrapper", "Process start command"),
        ] {
            let Some(value) = v.get(key) else { continue };
            let Some(command) = value.as_str().or_else(|| text(value, "command")) else { continue };
            let keys_too = !matches!(key, "statusLine" | "fileSuggestion" | "processWrapper");
            let f = Finding::grant(Area::Automation, "Helper commands", title)
                .summary(if keys_too {
                    "Claude Code runs this command to get a key or a sign-in."
                } else {
                    "Claude Code runs this command automatically."
                })
                .access(if keys_too { &[Access::RunCommands, Access::UseAccounts] } else { &[Access::RunCommands] })
                .reach(Reach::Account)
                .risk(if keys_too { Risk::Medium } else { Risk::Low })
                .detail("Command", secrets::clean_command(command));
            found.add(self.finish(
                f,
                key,
                Preset::CleanSlate,
                vec![self.key(&[key])],
                "Claude Code does not run this command.",
            ));
        }
    }

    fn variables(&self, v: &Value, found: &mut Found) {
        let Some(env) = v.get("env").and_then(Value::as_object) else { return };
        let mut other = Vec::new();
        for (name, value) in env {
            let key = format!("env.{name}");
            let actions = vec![self.key(&["env", name])];
            if secrets::is_secret_name(name) {
                let f = Finding::grant(Area::SignIns, "Keys in settings", name.as_str())
                    .summary("This file contains a key as text. Claude and all its commands can use the key.")
                    .access(&[Access::UseAccounts])
                    .reach(Reach::Item)
                    .risk(Risk::High)
                    .detail("Value", "The app does not show or save the value in reports.");
                found.add(self.finish(f, &key, Preset::CleanSlate, actions, "Claude cannot use this key."));
            } else if name.ends_with("_BASE_URL") || name.to_uppercase().ends_with("_PROXY") {
                let f = Finding::grant(Area::Connections, "Other servers", name.as_str())
                    .summary("Claude Code sends its data through this server.")
                    .access(&[Access::UseNetwork])
                    .risk(Risk::Medium)
                    .detail("Server", secrets::clean_url(value.as_str().unwrap_or("")));
                found.add(self.finish(f, &key, Preset::CleanSlate, actions, "Claude Code uses the standard server."));
            } else {
                other.push(name.clone());
            }
        }
        if !other.is_empty() {
            found.add(
                Finding::note(Area::Commands, "Environment", count(other.len(), "environment variable"))
                    .summary("Claude Code gives these variables to all commands.")
                    .scope(self.scope)
                    .source(self.env.source(self.file, Some("env")))
                    .detail("Names", some_names(&other)),
            );
        }
    }

    fn servers(&self, v: &Value, found: &mut Found) {
        if is_true(v, "enableAllProjectMcpServers") {
            let f = Finding::grant(Area::Connections, "Server approvals", "All project servers")
                .summary("Claude Code starts every MCP server that a project contains, without a question.")
                .access(&[Access::RunCommands, Access::UseNetwork])
                .reach(Reach::Account)
                .risk(Risk::High);
            found.add(self.finish(
                f,
                "enableAllProjectMcpServers",
                Preset::Access,
                vec![self.key(&["enableAllProjectMcpServers"])],
                "Claude Code asks you before it starts a project server.",
            ));
        }
        for name in strings(v.get("enabledMcpjsonServers")) {
            let f = Finding::grant(Area::Connections, "Server approvals", name)
                .summary("Claude Code starts the project server with this name without a question.")
                .access(&[Access::RunCommands, Access::UseNetwork])
                .reach(if self.owner == Owner::User { Reach::Account } else { Reach::Project })
                .risk(Risk::Medium);
            found.add(self.finish(
                f,
                "enabledMcpjsonServers",
                Preset::Access,
                vec![self.item(&["enabledMcpjsonServers"], name)],
                "Claude Code asks you before it starts this server.",
            ));
        }
        for host in v.get("sshConfigs").and_then(Value::as_array).into_iter().flatten() {
            let address = text(host, "sshHost").unwrap_or("Unknown computer");
            let f = Finding::grant(Area::Connections, "Other computers", text(host, "name").unwrap_or(address))
                .summary("Claude can start sessions on this computer through SSH.")
                .access(&[Access::RunCommands, Access::UseNetwork])
                .risk(Risk::Medium)
                .detail("Address", address);
            found.add(self.finish(
                f,
                "sshConfigs",
                Preset::Access,
                vec![self.item(&["sshConfigs"], host.clone())],
                "The Claude app does not show this computer.",
            ));
        }
    }

    fn plugins(&self, v: &Value, found: &mut Found) {
        for (id, on) in v.get("enabledPlugins").and_then(Value::as_object).into_iter().flatten() {
            if on.as_bool() == Some(false) {
                continue;
            }
            let (name, market) = id.split_once('@').unwrap_or((id, ""));
            let f = Finding::grant(Area::Extensions, "Plugins", name)
                .summary("A plugin can add commands, hooks and servers to Claude Code.")
                .access(&[Access::RunCommands])
                .reach(if self.owner == Owner::User { Reach::Account } else { Reach::Project })
                .risk(Risk::Medium)
                .detail("From", market);
            found.add(self.finish(
                f,
                "enabledPlugins",
                Preset::CleanSlate,
                vec![self.key(&["enabledPlugins", id])],
                "Claude Code does not load this plugin.",
            ));
        }
        for (name, _) in v.get("extraKnownMarketplaces").and_then(Value::as_object).into_iter().flatten() {
            let f = Finding::grant(Area::Extensions, "Plugin sources", name.as_str())
                .summary("Claude Code can get plugins from this source.")
                .access(&[Access::UseNetwork])
                .risk(Risk::Low);
            found.add(self.finish(
                f,
                "extraKnownMarketplaces",
                Preset::CleanSlate,
                vec![self.key(&["extraKnownMarketplaces", name])],
                "Claude Code does not use this plugin source.",
            ));
        }
    }

    fn switches(&self, v: &Value, found: &mut Found) {
        for (key, area, group, title, summary, reach, risk, effect) in [
            (
                "skipDangerousModePermissionPrompt",
                Area::Commands,
                "Permission mode",
                "No warning before bypass mode",
                "Claude Code does not show the warning when a session starts in bypass mode.",
                Reach::Account,
                Risk::Medium,
                "Claude Code shows the warning again.",
            ),
            (
                "skipAutoPermissionPrompt",
                Area::Commands,
                "Permission mode",
                "No question before auto mode",
                "Claude Code does not ask you when a session starts in auto mode.",
                Reach::Account,
                Risk::Low,
                "Claude Code asks you again.",
            ),
            (
                "remoteControlAtStartup",
                Area::Connections,
                "Remote control",
                "Remote Control at start",
                "You can control each new session from claude.ai and from your phone.",
                Reach::Account,
                Risk::Medium,
                "Remote Control starts only when you start it.",
            ),
        ] {
            if is_true(v, key) {
                let f = Finding::grant(area, group, title)
                    .summary(summary)
                    .access(&[Access::RunCommands])
                    .reach(reach)
                    .risk(risk);
                found.add(self.finish(f, key, Preset::Access, vec![self.key(&[key])], effect));
            }
        }
        if let Some(auto) = v.get("autoMode") {
            for key in ["allow", "environment"] {
                let items: Vec<&str> = strings(auto.get(key)).filter(|s| *s != "$defaults").collect();
                if !items.is_empty() {
                    let f = Finding::grant(
                        Area::Commands,
                        "Permission mode",
                        if key == "allow" { "More freedom in auto mode" } else { "Trusted places in auto mode" },
                    )
                    .summary("Auto mode permits these actions without a question.")
                    .access(&[Access::RunCommands])
                    .reach(Reach::Account)
                    .risk(Risk::Medium)
                    .detail("Rules", items.join("\n"));
                    found.add(self.finish(
                        f,
                        &format!("autoMode.{key}"),
                        Preset::Access,
                        vec![self.key(&["autoMode", key])],
                        "Auto mode uses its standard rules.",
                    ));
                }
            }
            let limits: Vec<&str> = ["soft_deny", "hard_deny"]
                .iter()
                .flat_map(|k| strings(auto.get(*k)))
                .filter(|s| *s != "$defaults")
                .collect();
            if !limits.is_empty() {
                found.add(
                    self.protect(
                        Area::Commands,
                        "Limits",
                        count(limits.len(), "auto mode limit"),
                        "autoMode",
                        "Auto mode blocks these actions.".into(),
                    )
                    .detail("Rules", limits.join("\n")),
                );
            }
        }
        for (key, area, title) in [
            ("disableClaudeAiConnectors", Area::Connections, "Connectors from claude.ai are off"),
            ("disableRemoteControl", Area::Connections, "Remote Control is off"),
            ("disableAllHooks", Area::Automation, "Hooks are off"),
        ] {
            if v.get(key) == Some(&json!(true)) {
                found.add(self.protect(area, "Limits", title.into(), key, "This setting limits Claude Code.".into()));
            }
        }
    }
}
