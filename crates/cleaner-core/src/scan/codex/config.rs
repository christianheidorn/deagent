//! Explains the entries of a `config.toml` file of Codex.

use crate::jsonfile::path as keys;
use crate::model::*;
use crate::scan::layer::Layer;
use crate::scan::{count, is_true, servers, some_names, strings, text, Found};
use crate::secrets;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

use Access::*;
const FILES: &[Access] = &[ReadFiles, ChangeFiles];

/// The entries of a table in the file.
fn table<'a>(v: &'a Value, path: &[&str]) -> impl Iterator<Item = (&'a String, &'a Value)> {
    at(v, path).and_then(Value::as_object).into_iter().flat_map(Map::iter)
}

fn at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(v, |v, k| v.get(k))
}

pub fn explain(l: &Layer, v: &Value, found: &mut Found) {
    mode(l, v, &[], found);
    for (name, profile) in table(v, &["profiles"]) {
        let scope = format!("Profile {name}");
        mode(&Layer { scope: &scope, ..*l }, profile, &["profiles", name], found);
    }
    sandbox(l, v, found);
    permission_profiles(l, v, found);
    projects(l, v, found);
    servers(l, v, found);
    connectors(l, v, found);
    computer_use(l, v, found);
    browser(l, v, found);
    l.hooks(v.get("hooks"), found);
    helpers(l, v, found);
    keys_and_providers(l, v, found);
    plugins(l, v, found);
    switches(l, v, found);
}

/// The rules of an administrator only make the access smaller.
pub fn requirements(l: &Layer, v: &Value, found: &mut Found) {
    let names: Vec<String> = v.as_object().into_iter().flat_map(Map::keys).cloned().collect();
    if !names.is_empty() {
        found.add(
            l.protect(
                Area::Commands,
                "Limits",
                "Rules of your organization".into(),
                "requirements",
                "Your organization limits what Codex can do on this Mac.".into(),
            )
            .detail("Settings", some_names(&names)),
        );
    }
}

/// How much freedom a session has. `path` is the place of `v` in the file.
fn mode(l: &Layer, v: &Value, path: &[&str], found: &mut Found) {
    let full = |key| [path, &[key]].concat();
    let sandbox = ["sandbox_mode", "default_permissions"].into_iter().find_map(|k| Some((k, text(v, k)?)));
    let open = sandbox.is_some_and(|(_, s)| s.ends_with("danger-full-access"));
    match sandbox {
        Some((key, _)) if open => {
            let f = Finding::grant(Area::Commands, "Permission mode", "Full access at start")
                .summary("New sessions have no sandbox. Codex can read and change all your files and use the network.")
                .access(&[ReadFiles, ChangeFiles, RunCommands, UseNetwork])
                .reach(Reach::Account)
                .risk(Risk::High);
            found.add(l.finish(
                f,
                key,
                Preset::Access,
                vec![l.key(&full(key))],
                "New sessions start in the standard sandbox.",
            ));
        }
        Some((key, name)) => {
            let title = match name.trim_start_matches(':') {
                "read-only" => "Codex can only read files",
                "workspace" | "workspace-write" => "Codex can change only the project folder",
                _ => "Codex uses your own permission profile",
            };
            found.add(
                l.protect(
                    Area::Commands,
                    "Limits",
                    title.into(),
                    key,
                    "The sandbox applies this limit to all commands.".into(),
                )
                .detail("Setting", name),
            );
        }
        None => {}
    }
    if text(v, "approval_policy") == Some("never") {
        let f = Finding::grant(Area::Commands, "Permission mode", "No questions at start")
            .summary(if open {
                "New sessions do not ask you before commands and file changes."
            } else {
                "New sessions do not ask you. The sandbox still limits the commands."
            })
            .access(&[ReadFiles, ChangeFiles, RunCommands])
            .reach(if open { Reach::Account } else { Reach::Project })
            .risk(if open { Risk::High } else { Risk::Medium });
        found.add(l.finish(
            f,
            "approval_policy",
            Preset::Access,
            vec![l.key(&full("approval_policy"))],
            "Codex asks you before it leaves the sandbox.",
        ));
    }
    if text(v, "approvals_reviewer") == Some("auto_review") {
        let f = Finding::grant(Area::Commands, "Permission mode", "Automatic review in place of you")
            .summary("A second model answers most of the questions of Codex. You do not see them.")
            .access(&[RunCommands])
            .reach(Reach::Account)
            .risk(Risk::Medium);
        // Without this key, the ChatGPT app uses the automatic review.
        let action = Action::SetValue {
            file: l.file.to_path_buf(),
            path: keys(&full("approvals_reviewer")),
            value: json!("user"),
        };
        found.add(l.finish(
            f,
            "approvals_reviewer",
            Preset::Access,
            vec![action],
            "You answer the questions of Codex.",
        ));
    }
}

fn sandbox(l: &Layer, v: &Value, found: &mut Found) {
    const KEY: &str = "sandbox_workspace_write";
    let Some(s) = v.get(KEY) else { return };
    if is_true(s, "network_access") {
        let f = Finding::grant(Area::Commands, "Sandbox exceptions", "Network for all commands")
            .summary("Commands in the sandbox can use the network and send data.")
            .access(&[UseNetwork])
            .reach(Reach::Account)
            .risk(Risk::Medium);
        found.add(l.finish(
            f,
            "sandbox_workspace_write.network_access",
            Preset::Access,
            vec![l.key(&[KEY, "network_access"])],
            "Codex asks you before a command uses the network.",
        ));
    }
    for dir in strings(s.get("writable_roots")) {
        let full = l.env.expand(dir, l.base);
        let reach = l.env.folder_reach(&full);
        let f = Finding::grant(Area::Folders, "Sandbox exceptions", l.env.show(&full))
            .summary("Commands in the sandbox can change files here, in addition to the project folder.")
            .access(FILES)
            .reach(reach)
            .risk(if reach >= Reach::Account { Risk::High } else { Risk::Medium });
        found.add(l.finish(
            f,
            "sandbox_workspace_write.writable_roots",
            Preset::Access,
            vec![l.item(&[KEY, "writable_roots"], dir)],
            "The sandbox limit applies here again.",
        ));
    }
}

/// The `[permissions.<name>]` tables. The user can select one for a session.
fn permission_profiles(l: &Layer, v: &Value, found: &mut Found) {
    for (name, profile) in table(v, &["permissions"]) {
        let mut blocked = Vec::new();
        for (dir, access) in table(profile, &["filesystem"]) {
            let real = dir == ":root" || dir.starts_with(['/', '~']);
            let change = match access.as_str() {
                Some("write") if real => true,
                Some("read") if real => false,
                Some("deny" | "none") => {
                    blocked.push(dir.clone());
                    continue;
                }
                _ => continue,
            };
            let full = if dir == ":root" { PathBuf::from("/") } else { l.env.expand(dir, l.base) };
            let reach = l.env.folder_reach(&full);
            let f = Finding::grant(Area::Folders, "Permission profiles", l.env.show(&full))
                .summary(format!(
                    "With the profile “{name}”, Codex can {} files here.",
                    if change { "read and change" } else { "read" }
                ))
                .access(if change { FILES } else { &[ReadFiles] })
                .reach(reach)
                .risk(match (reach >= Reach::Account, change) {
                    (true, _) => Risk::High,
                    (_, true) => Risk::Medium,
                    _ => Risk::Low,
                });
            found.add(l.finish(
                f,
                &format!("permissions.{name}.filesystem"),
                Preset::Access,
                vec![l.key(&["permissions", name, "filesystem", dir])],
                "The profile does not include this folder.",
            ));
        }
        if !blocked.is_empty() {
            let title = if blocked.len() == 1 {
                "1 place that Codex cannot open".to_string()
            } else {
                format!("{} places that Codex cannot open", blocked.len())
            };
            found.add(
                l.protect(
                    Area::Folders,
                    "Limits",
                    title,
                    &format!("permissions.{name}.filesystem"),
                    format!("The permission profile “{name}” applies this limit."),
                )
                .detail("Items", blocked.join("\n")),
            );
        }
        if at(profile, &["network", "enabled"]) == Some(&json!(true)) {
            let sites: Vec<String> = table(profile, &["network", "domains"])
                .filter(|(_, a)| a.as_str() == Some("allow"))
                .map(|(d, _)| d.clone())
                .collect();
            let f = Finding::grant(Area::Commands, "Permission profiles", format!("Network in the profile {name}"))
                .summary(format!("With the profile “{name}”, commands can use the network."))
                .access(&[UseNetwork])
                .reach(Reach::Account)
                .risk(Risk::Medium)
                .detail("Websites", sites.join("\n"));
            found.add(l.finish(
                f,
                &format!("permissions.{name}.network"),
                Preset::Access,
                vec![l.key(&["permissions", name, "network", "enabled"])],
                "Commands with this profile cannot use the network.",
            ));
        }
    }
}

fn projects(l: &Layer, v: &Value, found: &mut Found) {
    for (dir, project) in table(v, &["projects"]) {
        if text(project, "trust_level") != Some("trusted") {
            continue;
        }
        let path = PathBuf::from(dir);
        let shown = l.env.show(&path);
        let reach = l.env.folder_reach(&path);
        let mut f = Finding::grant(Area::Folders, "Trusted folders", shown.clone())
            .summary("You trust this folder. Codex can use the settings, hooks and rules in it.")
            .access(&[ReadFiles, RunCommands])
            .reach(reach)
            .risk(if reach >= Reach::Account { Risk::High } else { Risk::Low });
        // A look at a protected folder makes macOS show a dialog.
        if !l.env.is_protected_by_macos(&path) && !path.exists() {
            f = f.detail("Note", "This folder does not exist now. If you make it again, the trust applies again.");
        }
        let f = l.finish(
            f,
            "projects",
            Preset::Access,
            vec![l.key(&["projects", dir])],
            "Codex asks you again if you trust this folder.",
        );
        found.add(f.scope(format!("Project {shown}")));
    }
}

/// The tools that need no question. `place` is the table with the settings.
fn free_tools(l: &Layer, name: &str, entry: &Value, place: &str, word: &str, found: &mut Found) {
    let group = "Server tools without a question";
    let mut add = |title: String, summary: String, risk, path: &[&str]| {
        let f = Finding::grant(Area::Connections, group, title)
            .summary(summary)
            .access(&[UseNetwork, UseAccounts])
            .risk(risk);
        found.add(l.finish(
            f,
            &path.join("."),
            Preset::Access,
            vec![l.key(path)],
            "Codex asks you before it uses these tools.",
        ));
    };
    if text(entry, "default_tools_approval_mode") == Some("approve") {
        let (title, summary) = if name == "_default" {
            (
                "mcp__all_connectors".to_string(),
                "Codex can use all tools of all connectors without a question.".to_string(),
            )
        } else {
            (format!("mcp__{name}"), format!("Codex can use all tools of the {word} “{name}” without a question."))
        };
        add(title, summary, Risk::Medium, &[place, name, "default_tools_approval_mode"]);
    }
    for (tool, settings) in table(entry, &["tools"]) {
        if text(settings, "approval_mode") == Some("approve") {
            add(
                format!("mcp__{name}__{tool}"),
                format!("Codex can use “{tool}” of the {word} “{name}” without a question."),
                Risk::Low,
                &[place, name, "tools", tool, "approval_mode"],
            );
        }
    }
}

fn servers(l: &Layer, v: &Value, found: &mut Found) {
    for (name, entry) in table(v, &["mcp_servers"]) {
        let mut f = servers::explain(App::ChatGpt, name, entry);
        if entry.get("enabled") == Some(&json!(false)) {
            f.kind = Kind::Note;
            f = f.summary("This server is in the settings, but it is off.");
        }
        found.add(l.finish(
            f,
            "mcp_servers",
            Preset::Access,
            vec![l.key(&["mcp_servers", name])],
            "Codex does not start or use this server.",
        ));
        free_tools(l, name, entry, "mcp_servers", "server", found);
    }
}

fn connectors(l: &Layer, v: &Value, found: &mut Found) {
    for (name, entry) in table(v, &["apps"]) {
        free_tools(l, name, entry, "apps", "connector", found);
    }
}

fn computer_use(l: &Layer, v: &Value, found: &mut Found) {
    let group = "Computer use";
    const SCREEN: &[Access] = &[ControlMac, SeeScreen];
    if at(v, &["computer_use", "default_app_access"]) == Some(&json!("allow")) {
        let f = Finding::grant(Area::Mac, group, "All apps without a question")
            .summary("ChatGPT can see and control every app on this Mac without a question.")
            .access(SCREEN)
            .reach(Reach::Mac)
            .risk(Risk::High);
        found.add(l.finish(
            f,
            "computer_use.default_app_access",
            Preset::Access,
            vec![l.key(&["computer_use", "default_app_access"])],
            "ChatGPT asks you before it controls an app.",
        ));
    }
    const APPS: [&str; 3] = ["computer_use", "macos", "bundle_ids"];
    let with = |access: &str| -> Vec<&String> {
        table(v, &APPS).filter(|(_, a)| a.as_str() == Some(access)).map(|(id, _)| id).collect()
    };
    let join = |ids: &[&String]| ids.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n");
    let free = with("allow");
    if !free.is_empty() {
        let f = Finding::grant(Area::Mac, group, format!("Apps without a question ({})", free.len()))
            .summary("ChatGPT can see and control these apps without a question.")
            .access(SCREEN)
            .reach(Reach::Account)
            .risk(Risk::High)
            .detail("Apps", join(&free));
        let actions = free.iter().map(|id| l.key(&[&APPS[..], &[id.as_str()]].concat())).collect();
        found.add(l.finish(
            f,
            "computer_use.macos.bundle_ids",
            Preset::Access,
            actions,
            "ChatGPT asks you before it controls an app.",
        ));
    }
    let blocked = with("deny");
    if !blocked.is_empty() {
        found.add(
            l.protect(
                Area::Mac,
                "Limits",
                count(blocked.len(), "blocked app"),
                "computer_use.macos.bundle_ids",
                "ChatGPT cannot control these apps.".into(),
            )
            .detail("Apps", join(&blocked)),
        );
    }
}

fn browser(l: &Layer, v: &Value, found: &mut Found) {
    const RIGHTS: [(&str, &str, &str); 4] = [
        (
            "access",
            "All websites without a question",
            "ChatGPT can use every website in your browser without a question.",
        ),
        ("uploads", "Uploads to all websites", "ChatGPT can send files to every website without a question."),
        ("downloads", "Downloads from all websites", "ChatGPT can get files from every website without a question."),
        (
            "full_cdp_access",
            "Full control of all websites",
            "ChatGPT has the developer control of every website in your browser.",
        ),
    ];
    let group = "Browser control";
    for (key, title, summary) in RIGHTS {
        if at(v, &["browser_use", "default_origin_policy", key]) == Some(&json!("allow")) {
            let f = Finding::grant(Area::Browsers, group, title)
                .summary(summary)
                .access(&[UseNetwork, UseAccounts, ControlMac])
                .reach(Reach::Account)
                .risk(if key == "downloads" { Risk::Medium } else { Risk::High });
            found.add(l.finish(
                f,
                "browser_use.default_origin_policy",
                Preset::Access,
                vec![l.key(&["browser_use", "default_origin_policy", key])],
                "ChatGPT asks you before it does this.",
            ));
        }
    }
    if at(v, &["browser_use", "allow_history_access"]) == Some(&json!(true)) {
        let f = Finding::grant(Area::Browsers, group, "Browser history")
            .summary("ChatGPT can read the list of websites that you visited.")
            .access(&[PersonalData])
            .reach(Reach::Account)
            .risk(Risk::Medium);
        found.add(l.finish(
            f,
            "browser_use.allow_history_access",
            Preset::Access,
            vec![l.key(&["browser_use", "allow_history_access"])],
            "ChatGPT cannot read your browser history.",
        ));
    }
    let (mut free, mut actions, mut blocked) = (Vec::new(), Vec::new(), Vec::new());
    for (origin, policy) in table(v, &["browser_use", "origins"]) {
        for (key, ..) in RIGHTS {
            match text(policy, key) {
                Some("allow") => {
                    actions.push(l.key(&["browser_use", "origins", origin, key]));
                    if free.last() != Some(origin) {
                        free.push(origin.clone());
                    }
                }
                Some("deny") if blocked.last() != Some(origin) => blocked.push(origin.clone()),
                _ => {}
            }
        }
    }
    if !free.is_empty() {
        let f =
            Finding::grant(Area::Browsers, "Allowed websites", format!("Websites without a question ({})", free.len()))
                .summary("ChatGPT can use these websites in your browser, with your sign-ins.")
                .access(&[UseNetwork, UseAccounts])
                .risk(Risk::Medium)
                .detail("Websites", free.join("\n"));
        found.add(l.finish(
            f,
            "browser_use.origins",
            Preset::Access,
            actions,
            "ChatGPT asks you before it uses these websites.",
        ));
    }
    if !blocked.is_empty() {
        found.add(
            l.protect(
                Area::Browsers,
                "Limits",
                count(blocked.len(), "limited website"),
                "browser_use.origins",
                "You refused some or all actions on these websites.".into(),
            )
            .detail("Websites", blocked.join("\n")),
        );
    }
}

fn helpers(l: &Layer, v: &Value, found: &mut Found) {
    let command = secrets::clean_args(strings(v.get("notify")));
    if !command.is_empty() {
        let f = Finding::grant(Area::Automation, "Helper commands", "Notification command")
            .summary("Codex runs this command each time it completes a task.")
            .access(&[RunCommands])
            .reach(Reach::Account)
            .risk(Risk::Medium)
            .detail("Command", command);
        found.add(l.finish(
            f,
            "notify",
            Preset::CleanSlate,
            vec![l.key(&["notify"])],
            "Codex does not run this command.",
        ));
    }
}

fn keys_and_providers(l: &Layer, v: &Value, found: &mut Found) {
    let mut key_as_text = |name: &str, path: &[&str]| {
        let f = Finding::grant(Area::SignIns, "Keys in settings", name)
            .summary("This file contains a key as text. Codex can use the key, and other programs can read it.")
            .access(&[UseAccounts])
            .risk(Risk::High)
            .detail("Value", "The app does not show or save the value in reports.");
        found.add(l.finish(f, &path.join("."), Preset::CleanSlate, vec![l.key(path)], "Codex cannot use this key."));
    };
    for (name, _) in table(v, &["shell_environment_policy", "set"]).filter(|(n, _)| secrets::is_secret_name(n)) {
        key_as_text(name, &["shell_environment_policy", "set", name]);
    }
    for (id, provider) in table(v, &["model_providers"]) {
        if text(provider, "experimental_bearer_token").is_some() {
            key_as_text(
                &format!("Key of the model service {id}"),
                &["model_providers", id, "experimental_bearer_token"],
            );
        }
        for (name, _) in table(provider, &["http_headers"]).filter(|(n, _)| secrets::is_secret_name(n)) {
            key_as_text(&format!("{name} ({id})"), &["model_providers", id, "http_headers", name]);
        }
    }
    let mut server = |title: &str, address: &str, key: &str, actions: Vec<Action>| {
        let f = Finding::grant(Area::Connections, "Other servers", title)
            .summary("Codex can send your prompts and files to this server.")
            .access(&[UseNetwork])
            .risk(Risk::Medium)
            .detail("Server", secrets::clean_url(address));
        found.add(l.finish(f, key, Preset::CleanSlate, actions, "Codex uses the standard server."));
    };
    for (id, provider) in table(v, &["model_providers"]) {
        let Some(address) = text(provider, "base_url") else { continue };
        let mut actions = vec![l.key(&["model_providers", id])];
        if text(v, "model_provider") == Some(id) {
            // Codex does not start if it cannot find the selected service.
            actions.push(l.key(&["model_provider"]));
        }
        server(text(provider, "name").unwrap_or(id), address, "model_providers", actions);
    }
    for key in ["openai_base_url", "chatgpt_base_url"] {
        if let Some(address) = text(v, key) {
            server(key, address, key, vec![l.key(&[key])]);
        }
    }
}

fn plugins(l: &Layer, v: &Value, found: &mut Found) {
    for (id, plugin) in table(v, &["plugins"]) {
        if id == "_default" || plugin.get("enabled") == Some(&json!(false)) {
            continue;
        }
        let (name, market) = id.split_once('@').unwrap_or((id, ""));
        let f = Finding::grant(Area::Extensions, "Plugins", name)
            .summary("A plugin can add skills, hooks, servers and connectors to Codex.")
            .access(&[RunCommands])
            .reach(if l.is_wide() { Reach::Account } else { Reach::Project })
            .risk(Risk::Medium)
            .detail("From", market);
        found.add(l.finish(
            f,
            "plugins",
            Preset::CleanSlate,
            vec![l.key(&["plugins", id])],
            "Codex does not load this plugin.",
        ));
    }
    for (name, market) in table(v, &["marketplaces"]) {
        let f = Finding::grant(Area::Extensions, "Plugin sources", name.as_str())
            .summary("Codex can get plugins from this source.")
            .access(&[UseNetwork])
            .risk(Risk::Low)
            .detail("Address", secrets::clean_url(text(market, "source").unwrap_or("")));
        found.add(l.finish(
            f,
            "marketplaces",
            Preset::CleanSlate,
            vec![l.key(&["marketplaces", name])],
            "Codex does not use this plugin source.",
        ));
    }
}

fn switches(l: &Layer, v: &Value, found: &mut Found) {
    let on = |path: &[&str]| at(v, path) == Some(&json!(true));
    match text(v, "web_search") {
        Some("live") => {
            let f = Finding::grant(Area::Commands, "Web search", "Live web search")
                .summary("Codex can read all websites through the search tool, without a question.")
                .access(&[UseNetwork])
                .reach(Reach::Item)
                .risk(Risk::Low);
            found.add(l.finish(
                f,
                "web_search",
                Preset::Access,
                vec![l.key(&["web_search"])],
                "Codex searches only in the stored index of OpenAI.",
            ));
        }
        Some("disabled") => found.add(l.protect(
            Area::Commands,
            "Limits",
            "Web search is off".into(),
            "web_search",
            "Codex cannot search the web.".into(),
        )),
        _ => {}
    }
    if on(&["features", "remote_control"]) {
        let f = Finding::grant(Area::Connections, "Remote control", "Remote control is on")
            .summary("You can control Codex on this Mac from your phone or from another computer.")
            .access(&[RunCommands])
            .reach(Reach::Account)
            .risk(Risk::Medium);
        found.add(l.finish(
            f,
            "features.remote_control",
            Preset::Access,
            vec![l.key(&["features", "remote_control"])],
            "Remote control starts only when you start it.",
        ));
    }
    if on(&["features", "chronicle"]) {
        let f = Finding::grant(Area::History, "ChatGPT app", "Computer History is on")
            .summary("ChatGPT records your clicks, your typing and the text in your apps, and makes notes from them.")
            .access(&[SeeScreen, PersonalData, KeepData])
            .reach(Reach::Mac)
            .risk(Risk::High);
        found.add(l.finish(
            f,
            "features.chronicle",
            Preset::Access,
            vec![l.key(&["features", "chronicle"])],
            "ChatGPT does not record your work. Also look at Settings > Computer history in the ChatGPT app.",
        ));
    }
    if on(&["features", "memories"]) || on(&["memories", "generate_memories"]) {
        let f = Finding::grant(Area::History, "Codex", "Memory is on")
            .summary("Codex writes notes about your work and uses them in later sessions.")
            .access(&[KeepData])
            .reach(Reach::Item)
            .risk(Risk::Low);
        let actions = [&["features", "memories"], &["memories", "generate_memories"]]
            .into_iter()
            .filter(|p| on(&p[..]))
            .map(|p| l.key(p))
            .collect();
        found.add(l.finish(f, "memories", Preset::CleanSlate, actions, "Codex does not make new notes."));
    }
    for (key, area, title) in [
        ("computer_use", Area::Mac, "Computer use is off"),
        ("browser_use", Area::Browsers, "Browser control is off"),
        ("apps", Area::Connections, "Connectors are off"),
        ("plugins", Area::Extensions, "Plugins are off"),
        ("hooks", Area::Automation, "Hooks are off"),
        ("remote_control", Area::Connections, "Remote control is off"),
    ] {
        if at(v, &["features", key]) == Some(&json!(false)) {
            found.add(l.protect(
                area,
                "Limits",
                title.into(),
                &format!("features.{key}"),
                "This setting limits Codex and the ChatGPT app.".into(),
            ));
        }
    }
}
