//! Finds the browser extensions of the assistants, their connections to this
//! Mac, and the add-ons in code editors.

use super::{list, Found};
use crate::env::Env;
use crate::model::*;

/// The browser extension of an assistant.
struct Extension {
    app: App,
    /// In the Chrome Web Store.
    id: &'static str,
    /// The file that connects the extension to this Mac, and its program.
    hosts: &'static [(&'static str, &'static str)],
}
const EXTENSIONS: [Extension; 2] = [
    Extension {
        app: App::Claude,
        id: "fcoeoabgfenejglbffodgkkbkcdhcgfn",
        hosts: &[
            ("com.anthropic.claude_browser_extension.json", "the Claude app"),
            ("com.anthropic.claude_code_browser_extension.json", "Claude Code"),
        ],
    },
    Extension {
        app: App::ChatGpt,
        id: "hehggadaopoacecdllhhajmbjkdcmajg",
        hosts: &[("com.openai.codexextension.json", "the ChatGPT app")],
    },
];
/// Browser name and its folder in `~/Library/Application Support`.
const BROWSERS: &[(&str, &str)] = &[
    ("Google Chrome", "Google/Chrome"),
    ("Google Chrome Beta", "Google/Chrome Beta"),
    ("Google Chrome Canary", "Google/Chrome Canary"),
    ("Chromium", "Chromium"),
    ("Microsoft Edge", "Microsoft Edge"),
    ("Brave", "BraveSoftware/Brave-Browser"),
    ("Arc", "Arc/User Data"),
    ("Vivaldi", "Vivaldi"),
    ("Opera", "com.operasoftware.Opera"),
];
const EDITORS: &[(&str, &str)] = &[
    ("Visual Studio Code", ".vscode/extensions"),
    ("Visual Studio Code Insiders", ".vscode-insiders/extensions"),
    ("VSCodium", ".vscode-oss/extensions"),
    ("Cursor", ".cursor/extensions"),
    ("Windsurf", ".windsurf/extensions"),
];

pub fn scan(env: &Env, found: &mut Found) {
    let mut places: Vec<(&str, std::path::PathBuf, bool)> = BROWSERS
        .iter()
        .map(|(name, dir)| (*name, env.app_support().join(dir).join("NativeMessagingHosts"), true))
        .collect();
    places.push(("Google Chrome", env.root.join("Library/Google/Chrome/NativeMessagingHosts"), false));
    places.push(("Microsoft Edge", env.root.join("Library/Microsoft/Edge/NativeMessagingHosts"), false));
    for e in &EXTENSIONS {
        let who = e.app.name();
        for (browser, dir, yours) in &places {
            for (name, program) in e.hosts {
                let file = dir.join(name);
                if !file.exists() {
                    continue;
                }
                let f = Finding::grant(Area::Browsers, "Browser connections", format!("{browser} to {program}"))
                    .apps(&[e.app])
                    .summary(format!("The {who} extension in {browser} can speak to {program} on this Mac."))
                    .access(&[Access::UseNetwork, Access::UseAccounts])
                    .reach(Reach::Account)
                    .risk(Risk::Medium)
                    .scope(*browser)
                    .source(env.source(&file, None));
                found.add(if *yours {
                    let effect = format!("The browser and {who} cannot speak to each other. {who} can make this connection again when you turn it on.");
                    f.auto(Preset::Access, vec![Action::MoveAway { path: file }], effect)
                } else {
                    f.manual("An administrator installed this file. An administrator must remove it.", None)
                });
            }
        }
        for (browser, dir) in BROWSERS {
            let base = env.app_support().join(dir);
            let profiles: Vec<String> = list(&base)
                .into_iter()
                .filter(|p| p == "Default" || p.starts_with("Profile "))
                .filter(|p| base.join(p).join("Extensions").join(e.id).is_dir())
                .collect();
            if profiles.is_empty() {
                continue;
            }
            found.add(
                Finding::grant(Area::Browsers, "Browser extensions", format!("{who} in {browser}"))
                    .apps(&[e.app])
                    .summary(format!("{who} can read and control the websites that you permit in this browser, with your sign-ins."))
                    .access(&[Access::UseNetwork, Access::UseAccounts, Access::SeeScreen])
                    .reach(Reach::Account)
                    .risk(Risk::High)
                    .scope(*browser)
                    .source(env.source(&base.join(&profiles[0]).join("Extensions").join(e.id), None))
                    .detail("Profiles", profiles.join(", "))
                    .manual(format!("Only the browser can remove an extension. Open the extension page of the browser and remove {who}."), None),
            );
        }
    }

    for (editor, dir) in EDITORS {
        let base = env.home.join(dir);
        for (app, start) in [(App::Claude, "anthropic.claude-code-"), (App::ChatGpt, "openai.chatgpt-")] {
            if let Some(name) = list(&base).into_iter().find(|n| n.starts_with(start)) {
                found.add(add_on(env, app, editor, &base.join(&name)));
            }
        }
    }
    let jetbrains = env.app_support().join("JetBrains");
    for ide in list(&jetbrains) {
        let dir = jetbrains.join(&ide).join("plugins/claude-code-jetbrains-plugin");
        if dir.is_dir() {
            found.add(add_on(env, App::Claude, &ide, &dir));
        }
    }
}

fn add_on(env: &Env, app: App, editor: &str, dir: &std::path::Path) -> Finding {
    let who = app.coder();
    Finding::grant(Area::Browsers, "Editor add-ons", format!("{who} in {editor}"))
        .apps(&[app])
        .summary(format!("{who} can see your open files and your selection in this editor."))
        .access(&[Access::ReadFiles, Access::ChangeFiles])
        .reach(Reach::Project)
        .risk(Risk::Low)
        .scope(editor)
        .source(env.source(dir, None))
        .manual(format!("Only the editor can remove an add-on. Open its extension list and remove {who}."), None)
}
