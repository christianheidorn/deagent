//! Explains MCP server entries. All assistants use almost the same format.

use super::{strings, text};
use crate::model::*;
use crate::secrets;
use serde_json::Value;

/// Makes a finding from one server entry, without a reset.
pub fn explain(app: App, name: &str, entry: &Value) -> Finding {
    let who = app.coder();
    let secret_names: Vec<&str> = ["env", "headers", "http_headers", "env_http_headers"]
        .iter()
        .filter_map(|k| entry.get(*k).and_then(Value::as_object))
        .flat_map(|m| m.keys())
        .map(String::as_str)
        .chain(text(entry, "bearer_token_env_var"))
        .filter(|k| secrets::is_secret_name(k))
        .collect();
    let mut access = Vec::new();
    let f = Finding::grant(Area::Connections, "MCP servers", name).apps(&[app]);
    let mut f = if let Some(url) = text(entry, "url") {
        access.push(Access::UseNetwork);
        access.push(Access::UseAccounts);
        f.summary(format!("{who} uses the tools of this online service."))
            .reach(Reach::Item)
            .detail("Address", secrets::clean_url(url))
    } else {
        access.push(Access::RunCommands);
        let command = text(entry, "command").unwrap_or("");
        let args: Vec<&str> = strings(entry.get("args")).collect();
        let program = command.rsplit('/').next().unwrap_or(command);
        let downloads = matches!(program, "npx" | "bunx" | "uvx" | "pnpx");
        let line = secrets::clean_args(std::iter::once(command).chain(args.iter().copied()));
        let f = f
            .summary(format!("{who} starts this program on your Mac. The program has your rights."))
            .reach(Reach::Account)
            .detail("Command", line);
        if downloads {
            access.push(Access::UseNetwork);
            f.detail("Caution", "This command can download new program code each time it starts.")
        } else {
            f
        }
    };
    if !secret_names.is_empty() {
        if !access.contains(&Access::UseAccounts) {
            access.push(Access::UseAccounts);
        }
        f = f.detail("Has keys", secret_names.join(", "));
    }
    f.access(&access).risk(Risk::Medium)
}
