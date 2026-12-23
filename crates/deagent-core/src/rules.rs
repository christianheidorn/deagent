//! Explains Claude Code permission rules, for example `Bash(npm run *)`.

use crate::env::Env;
use crate::model::{Access, Area, Reach, Risk};
use std::path::Path;

pub struct Meaning {
    pub area: Area,
    pub group: &'static str,
    pub summary: String,
    pub access: Vec<Access>,
    pub reach: Reach,
    pub risk: Risk,
}

const COMMANDS: &str = "Commands without a question";
const FILES: &str = "File rules";
const WEB: &str = "Web rules";
const TOOLS: &str = "Other tool rules";
const MCP: &str = "Server tools without a question";

/// Programs that can run any other code.
const RUNS_ANY_CODE: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "python",
    "python3",
    "node",
    "deno",
    "bun",
    "ruby",
    "perl",
    "php",
    "osascript",
    "eval",
    "exec",
    "env",
    "xargs",
    "ssh",
    "sudo",
    "su",
    "npx",
    "bunx",
    "uvx",
    "pnpx",
    "docker",
    "podman",
    "nohup",
    "find",
    "awk",
    "swift",
    "command",
];
const CHANGES_THE_MAC: &[&str] = &[
    "rm",
    "rmdir",
    "chmod",
    "chown",
    "dd",
    "kill",
    "killall",
    "pkill",
    "launchctl",
    "defaults",
    "security",
    "diskutil",
    "tccutil",
    "crontab",
];
const USES_THE_NETWORK: &[&str] = &[
    "curl",
    "wget",
    "scp",
    "rsync",
    "nc",
    "sftp",
    "ftp",
    "gh",
    "aws",
    "gcloud",
    "az",
    "vercel",
    "kubectl",
    "terraform",
    "doctl",
    "flyctl",
];
const ONLY_READS: &[&str] = &[
    "ls", "cat", "head", "tail", "grep", "rg", "wc", "pwd", "echo", "which", "file", "stat", "tree", "du", "df",
    "date", "whoami", "sort", "uniq", "cut", "diff", "jq", "basename", "dirname", "realpath", "uname", "ps", "lsof",
    "fd", "test", "true",
];
const GIT_READS: &[&str] = &["status", "log", "diff", "show", "branch", "blame", "ls-files", "rev-parse", "remote"];

fn split(rule: &str) -> (&str, Option<&str>) {
    match rule.split_once('(') {
        Some((tool, rest)) => (tool.trim(), Some(rest.strip_suffix(')').unwrap_or(rest).trim())),
        None => (rule.trim(), None),
    }
}

/// `base` is the folder that a relative path in the rule starts from.
pub fn explain(rule: &str, env: &Env, base: &Path) -> Meaning {
    let (tool, spec) = split(rule);
    let any = matches!(spec, None | Some("" | "*" | "**" | ":*"));
    match tool {
        "*" => Meaning {
            area: Area::Commands,
            group: TOOLS,
            summary: "Claude can use every tool without a question.".into(),
            access: vec![Access::ReadFiles, Access::ChangeFiles, Access::RunCommands, Access::UseNetwork],
            reach: Reach::Account,
            risk: Risk::High,
        },
        "Bash" | "PowerShell" | "Monitor" => command(if any { None } else { spec }, "Claude"),
        "Read" | "Glob" | "Grep" | "LS" | "NotebookRead" => files(if any { None } else { spec }, false, env, base),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => files(if any { None } else { spec }, true, env, base),
        "WebFetch" => {
            let domain = spec.and_then(|s| s.strip_prefix("domain:")).filter(|d| *d != "*");
            Meaning {
                area: Area::Commands,
                group: WEB,
                summary: match domain {
                    Some(d) => format!("Claude can read pages from {d} without a question."),
                    None => "Claude can read pages from all websites without a question.".into(),
                },
                access: vec![Access::UseNetwork],
                reach: if domain.is_some() { Reach::Item } else { Reach::Account },
                risk: if domain.is_some() { Risk::Low } else { Risk::Medium },
            }
        }
        "WebSearch" => Meaning {
            area: Area::Commands,
            group: WEB,
            summary: "Claude can search the web without a question.".into(),
            access: vec![Access::UseNetwork],
            reach: Reach::Item,
            risk: Risk::Low,
        },
        t if t.starts_with("mcp__") => server_tool(t),
        t => Meaning {
            area: Area::Commands,
            group: TOOLS,
            summary: match spec {
                Some(s) if !any => format!("Claude can use the {t} tool for “{s}” without a question."),
                _ => format!("Claude can use the {t} tool without a question."),
            },
            access: vec![Access::RunCommands],
            reach: Reach::Item,
            risk: Risk::Low,
        },
    }
}

/// Explains a terminal command that `who` can run without a question, for
/// example `npm run *`.
pub fn command(spec: Option<&str>, who: &str) -> Meaning {
    let make = |summary: String, reach, risk, extra: Option<Access>| Meaning {
        area: Area::Commands,
        group: COMMANDS,
        summary,
        access: std::iter::once(Access::RunCommands).chain(extra).collect(),
        reach,
        risk,
    };
    let Some(spec) = spec else {
        return make(
            format!("{who} can run every terminal command without a question."),
            Reach::Account,
            Risk::High,
            Some(Access::ChangeFiles),
        );
    };
    let open = spec.contains('*');
    // `npm run:*` and `npm run *` have the same meaning.
    let fixed = spec.split('*').next().unwrap_or("").trim_end();
    let fixed = if open { fixed.trim_end_matches(':') } else { fixed };
    let words: Vec<&str> = fixed.split_whitespace().skip_while(|w| w.contains('=') && !w.starts_with('-')).collect();
    let program = words.first().map(|w| w.rsplit('/').next().unwrap_or(w)).unwrap_or("");
    let second = words.get(1).copied().unwrap_or("");
    let is = |list: &[&str]| list.contains(&program);

    if program.is_empty() {
        return make(
            format!("{who} can run all commands that match “{spec}” without a question."),
            Reach::Account,
            Risk::High,
            None,
        );
    }
    if program == "sudo" {
        return make(
            format!("{who} can run commands with administrator rights without a question."),
            Reach::Mac,
            Risk::High,
            Some(Access::ControlMac),
        );
    }
    let runs_any_code =
        open && is(RUNS_ANY_CODE) && (words.len() == 1 || matches!(second, "-c" | "-lc" | "-e" | "run" | "exec" | "-"));
    if runs_any_code {
        return make(
            format!("{who} can use “{program}” to run all code without a question."),
            Reach::Account,
            Risk::High,
            None,
        );
    }
    if is(CHANGES_THE_MAC) {
        return make(
            if open {
                format!("{who} can run “{program}” on all files and items that you can change.")
            } else {
                format!("{who} can run this one “{program}” command without a question.")
            },
            if open { Reach::Account } else { Reach::Item },
            if open { Risk::High } else { Risk::Medium },
            Some(Access::ChangeFiles),
        );
    }
    let sends = is(USES_THE_NETWORK) || (program == "git" && matches!(second, "push" | ""));
    if sends {
        return make(
            if open {
                format!("{who} can use “{fixed}” to send data out of this Mac without a question.")
            } else {
                format!("{who} can run this one network command without a question.")
            },
            Reach::Item,
            if open { Risk::Medium } else { Risk::Low },
            Some(Access::UseNetwork),
        );
    }
    let reads = is(ONLY_READS) || (program == "git" && GIT_READS.contains(&second));
    make(
        match (open, reads) {
            (_, true) => format!("{who} can read data with “{fixed}” without a question."),
            (true, _) => format!("{who} can run all commands that start with “{fixed}” without a question."),
            (false, _) => format!("{who} can run this one command without a question."),
        },
        Reach::Item,
        if open && !reads { Risk::Medium } else { Risk::Low },
        None,
    )
}

fn files(spec: Option<&str>, change: bool, env: &Env, base: &Path) -> Meaning {
    let verb = if change { "change" } else { "read" };
    let access = if change { vec![Access::ReadFiles, Access::ChangeFiles] } else { vec![Access::ReadFiles] };
    let Some(spec) = spec else {
        return Meaning {
            area: Area::Folders,
            group: FILES,
            summary: format!("Claude can {verb} all files that you can open, without a question."),
            access,
            reach: Reach::Account,
            risk: Risk::High,
        };
    };
    // `//x` is a full path. `/x` starts at the project folder.
    let plain = if let Some(rest) = spec.strip_prefix("//") {
        format!("/{rest}")
    } else if let Some(rest) = spec.strip_prefix('/') {
        rest.to_string()
    } else {
        spec.to_string()
    };
    let fixed = match plain.find(['*', '?', '[', '{']) {
        Some(at) => plain[..at].rfind('/').map_or("", |s| &plain[..=s]).to_string(),
        None => plain.clone(),
    };
    let one_file = fixed == plain;
    let folder = env.expand(if fixed.is_empty() { "." } else { &fixed }, base);
    let reach = if one_file { Reach::Item } else { env.folder_reach(&folder) };
    Meaning {
        area: Area::Folders,
        group: FILES,
        summary: format!("Claude can {verb} files in {} without a question.", env.show(&folder)),
        access,
        reach,
        risk: match (reach, change) {
            (Reach::Account | Reach::Mac, _) => Risk::High,
            (_, true) => Risk::Medium,
            _ => Risk::Low,
        },
    }
}

fn server_tool(name: &str) -> Meaning {
    let rest = name.trim_start_matches("mcp__");
    let (server, tool) = rest.split_once("__").unwrap_or((rest, "*"));
    let every = tool.is_empty() || tool.contains('*');
    let lower = server.to_lowercase();
    if lower.contains("computer-use") || lower.contains("computer_use") {
        return Meaning {
            area: Area::Mac,
            group: "Computer use",
            summary: "Claude can use this screen control tool without a question.".into(),
            access: vec![Access::ControlMac, Access::SeeScreen],
            reach: Reach::Mac,
            risk: Risk::High,
        };
    }
    let browser = lower.contains("chrome") || lower.contains("browser") || lower.contains("playwright");
    Meaning {
        area: if browser { Area::Browsers } else { Area::Connections },
        group: MCP,
        summary: if every {
            format!("Claude can use all tools of the server “{server}” without a question.")
        } else {
            format!("Claude can use “{tool}” of the server “{server}” without a question.")
        },
        access: vec![Access::UseNetwork],
        reach: if browser && every { Reach::Account } else { Reach::Item },
        risk: if every || browser { Risk::Medium } else { Risk::Low },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::NoRunner;
    use std::sync::Arc;

    fn check(rule: &str) -> (Reach, Risk) {
        let env = Env::standard("/Users/a".into(), "/".into(), "a".into(), Arc::new(NoRunner));
        let m = explain(rule, &env, Path::new("/Users/a/Code/x"));
        (m.reach, m.risk)
    }

    #[test]
    fn open_command_rules_are_high_risk() {
        for r in ["Bash", "Bash(*)", "Bash(:*)", "Bash(python3:*)", "Bash(bash -c *)", "Bash(rm:*)", "*"] {
            assert_eq!(check(r), (Reach::Account, Risk::High), "{r}");
        }
        assert_eq!(check("Bash(sudo:*)"), (Reach::Mac, Risk::High));
    }

    #[test]
    fn small_command_rules_are_low_risk() {
        for r in ["Bash(ls:*)", "Bash(git status:*)", "Bash(npm test)", "Bash(git log *)"] {
            assert_eq!(check(r), (Reach::Item, Risk::Low), "{r}");
        }
        assert_eq!(check("Bash(npm run *)"), (Reach::Item, Risk::Medium));
        assert_eq!(check("Bash(git push:*)"), (Reach::Item, Risk::Medium));
        assert_eq!(check("Bash(python3 tool.py:*)"), (Reach::Item, Risk::Medium));
        assert_eq!(check("Bash(rm old.txt)"), (Reach::Item, Risk::Medium));
    }

    #[test]
    fn file_rules_use_the_folder() {
        assert_eq!(check("Read"), (Reach::Account, Risk::High));
        assert_eq!(check("Read(//**)"), (Reach::Mac, Risk::High));
        assert_eq!(check("Edit(~/**)"), (Reach::Account, Risk::High));
        assert_eq!(check("Read(~/Documents/**)"), (Reach::Account, Risk::High));
        assert_eq!(check("Read(/src/**)"), (Reach::Project, Risk::Low));
        assert_eq!(check("Edit(src/**)"), (Reach::Project, Risk::Medium));
        assert_eq!(check("Read(./README.md)"), (Reach::Item, Risk::Low));
    }

    #[test]
    fn web_and_server_rules() {
        assert_eq!(check("WebFetch(domain:x.com)"), (Reach::Item, Risk::Low));
        assert_eq!(check("WebFetch"), (Reach::Account, Risk::Medium));
        assert_eq!(check("mcp__gh__list"), (Reach::Item, Risk::Low));
        assert_eq!(check("mcp__gh"), (Reach::Item, Risk::Medium));
        assert_eq!(check("mcp__computer-use__left_click"), (Reach::Mac, Risk::High));
    }
}
