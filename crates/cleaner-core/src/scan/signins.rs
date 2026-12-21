//! Finds saved sign-ins. The scan reads names only, never secret values.

use super::Found;
use crate::env::Env;
use crate::jsonfile::path as keys;
use crate::model::*;

pub fn scan(env: &Env, found: &mut Found) {
    keychain(env, found);
    let file = env.config_dir.join(".credentials.json");
    if file.exists() {
        found.add(
            Finding::grant(Area::SignIns, "Claude accounts", "Claude Code sign-in as text")
                .summary("This file contains your sign-in as text. All programs that you start can read it.")
                .access(&[Access::UseAccounts])
                .risk(Risk::High)
                .source(env.source(&file, None))
                .auto(Preset::CleanSlate, vec![Action::MoveAway { path: file }], "Claude Code signs out."),
        );
    }
    let file = env.desktop_dir().join("config.json");
    if let Some(v) = found.json(env, &file) {
        let tokens: Vec<&str> = ["oauth:tokenCache", "oauth:tokenCacheV2"]
            .into_iter()
            .filter(|k| v.get(*k).is_some_and(|t| !t.is_null()))
            .collect();
        if !tokens.is_empty() {
            let actions = tokens.iter().map(|k| Action::RemoveKey { file: file.clone(), path: keys(&[k]) }).collect();
            found.add(
                Finding::grant(Area::SignIns, "Claude accounts", "Claude app sign-in")
                    .summary("The Claude app keeps an encrypted sign-in key for coding sessions here.")
                    .access(&[Access::UseAccounts])
                    .risk(Risk::Medium)
                    .scope("Claude app")
                    .source(env.source(&file, Some(tokens[0])))
                    .auto(Preset::CleanSlate, actions, "The Claude app makes a new key after you sign in."),
            );
        }
    }
}

struct Item {
    service: String,
    account: String,
}

/// Reads the names from the output of `security dump-keychain`. Without the
/// `-d` option, this command shows no passwords and no dialogs.
fn parse(dump: &str) -> Vec<Item> {
    let value = |line: &str| -> Option<String> {
        let (_, v) = line.split_once("<blob>=")?;
        let start = v.find('"')?;
        let end = v.rfind('"')?;
        (end > start).then(|| v[start + 1..end].to_string())
    };
    dump.split("keychain: ")
        .filter_map(|block| {
            let find = |key: &str| block.lines().find(|l| l.trim_start().starts_with(key)).and_then(value);
            Some(Item { service: find("\"svce\"")?, account: find("\"acct\"").unwrap_or_default() })
        })
        .collect()
}

fn keychain(env: &Env, found: &mut Found) {
    let present = super::present(env);
    let out = match env.runner.run("/usr/bin/security", &["dump-keychain"]) {
        Ok(out) if out.ok => out,
        _ => {
            found.gap("Keychain", "The scan could not read the names of your Keychain items.", false);
            return;
        }
    };
    for item in parse(&out.stdout) {
        let lower = item.service.to_lowercase();
        let app = if lower.contains("claude") || lower.contains("anthropic") {
            App::Claude
        } else if lower.contains("codex") || lower.contains("openai") || lower.contains("chatgpt") {
            App::ChatGpt
        } else {
            continue;
        };
        let (title, summary, effect) = match item.service.as_str() {
            s if s.starts_with("Claude Code") && s.contains("-credentials") => (
                "Claude Code sign-in",
                "The Keychain holds your Claude Code sign-in and the sign-ins of its MCP servers.",
                "Claude Code signs out of Claude and of all its MCP servers.",
            ),
            s if s.starts_with("Claude Code") => (
                "Claude Code API key",
                "The Keychain holds an API key for Claude Code.",
                "Claude Code cannot use this key. The key itself stays valid.",
            ),
            "Claude Safe Storage" => (
                "Claude app storage key",
                "The Claude app uses this key to protect its saved sign-ins.",
                "The Claude app signs out, because it cannot read its saved sign-ins.",
            ),
            "Codex Auth" => (
                "ChatGPT sign-in",
                "The Keychain holds the sign-in of the ChatGPT app and Codex.",
                "The ChatGPT app and Codex sign out.",
            ),
            "Codex MCP Credentials" => (
                "Sign-in of an MCP server",
                "The Keychain holds the sign-in of an MCP server that Codex uses.",
                "Codex signs out of this server.",
            ),
            "codex" => (
                "Codex encryption key",
                "Codex uses this key to protect its saved keys and sign-ins.",
                "Codex cannot read its saved keys and sign-ins.",
            ),
            "Codex Safe Storage" | "ChatGPT Safe Storage" => (
                "ChatGPT app storage key",
                "The ChatGPT app uses this key to protect its saved sign-ins.",
                "The ChatGPT app signs out, because it cannot read its saved sign-ins.",
            ),
            _ => ("", "", ""),
        };
        let known = !title.is_empty();
        // Many other programs save keys of OpenAI.
        if app == App::ChatGpt && !known && !present.contains(&app) {
            continue;
        }
        let f = Finding::grant(
            Area::SignIns,
            match app {
                _ if !known => "Keys from other apps",
                App::Claude => "Claude accounts",
                App::ChatGpt => "ChatGPT accounts",
            },
            if known { title } else { &item.service },
        )
        .apps(&[app])
        .summary(match app {
            _ if known => summary,
            App::Claude => "Another app or script saved this Keychain item. Its name contains Claude or Anthropic.",
            App::ChatGpt => {
                "Another app or script saved this Keychain item. Its name contains OpenAI, ChatGPT or Codex."
            }
        })
        .access(&[Access::UseAccounts])
        .reach(Reach::Item)
        .risk(if known { Risk::Medium } else { Risk::Low })
        .scope("Keychain")
        .detail("Keychain item", item.service.clone())
        .detail("Keychain account", item.account.clone());
        found.add(if known {
            f.auto(
                Preset::CleanSlate,
                vec![Action::DeleteKeychainItem { service: item.service, account: item.account }],
                effect,
            )
        } else {
            f.manual("This item belongs to another app. Open Keychain Access to remove it.", None)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keychain_names() {
        let dump = r#"keychain: "/Users/a/Library/Keychains/login.keychain-db"
version: 512
class: "genp"
attributes:
    0x00000007 <blob>="Claude Code-credentials"
    "acct"<blob>="a"
    "svce"<blob>="Claude Code-credentials"
keychain: "/Users/a/Library/Keychains/login.keychain-db"
class: "genp"
attributes:
    "acct"<blob>=<NULL>
    "svce"<blob>=0x436C61756465  "Claude Safe Storage"
"#;
        let items = parse(dump);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].service, "Claude Code-credentials");
        assert_eq!(items[0].account, "a");
        assert_eq!(items[1].service, "Claude Safe Storage");
        assert_eq!(items[1].account, "");
    }
}
