//! Finds the data that the assistants keep about your work.

use super::{count, list, Found};
use crate::env::Env;
use crate::model::*;
use std::path::{Path, PathBuf};

pub(super) fn add_up(path: &Path, files: &mut usize, bytes: &mut u64) {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return };
    if meta.is_file() {
        *files += 1;
        *bytes += meta.len();
    } else if meta.is_dir() {
        for e in std::fs::read_dir(path).into_iter().flatten().flatten() {
            add_up(&e.path(), files, bytes);
        }
    }
}

pub(super) fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0)
    } else if mb >= 1.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{:.0} KB", (bytes as f64 / 1e3).ceil())
    }
}

/// Data that belongs together. A reset moves all of it.
struct Group<'a> {
    app: App,
    /// The program that keeps the data. It is also the name of the group.
    program: &'a str,
    title: &'a str,
    summary: &'a str,
    /// Conversations, which can contain private data.
    private: bool,
    preset: Preset,
    base: &'a Path,
    names: Vec<String>,
    effect: &'a str,
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|n| n.to_string()).collect()
}

fn claude<'a>(code: &'a Path, app: &'a Path) -> Vec<Group<'a>> {
    let group = |program, title, summary, base, list: &[&str], effect| Group {
        app: App::Claude,
        program,
        title,
        summary,
        private: false,
        preset: Preset::CleanSlate,
        base,
        names: names(list),
        effect,
    };
    vec![
        Group {
            private: true,
            ..group(
                "Claude Code",
                "Conversations and memory",
                "Claude Code keeps your conversations here as text, with file contents and command output.",
                code,
                &["projects"],
                "Claude Code has no old conversations and no memory of your projects.",
            )
        },
        group(
            "Claude Code",
            "Prompt history",
            "Claude Code keeps the prompts that you typed.",
            code,
            &["history.jsonl"],
            "Claude Code has no old prompts.",
        ),
        group(
            "Claude Code",
            "File copies",
            "Claude Code keeps copies of files before it changes them.",
            code,
            &["file-history"],
            "Claude Code cannot undo old file changes.",
        ),
        group(
            "Claude Code",
            "Other session data",
            "Claude Code keeps pasted text, plans, logs and copies of its settings here.",
            code,
            &[
                "paste-cache",
                "image-cache",
                "uploads",
                "plans",
                "tasks",
                "todos",
                "session-env",
                "shell-snapshots",
                "debug",
                "backups",
                "logs",
                "statsig",
                "telemetry",
            ],
            "Claude Code starts without old session data.",
        ),
        Group {
            preset: Preset::Pick,
            ..group(
                "Claude Code",
                "Instructions for all projects",
                "Claude reads this file at the start of each session.",
                code,
                &["CLAUDE.md"],
                "Claude does not have your instructions.",
            )
        },
        Group {
            private: true,
            ..group(
                "Claude app",
                "Sessions of the Claude app",
                "The Claude app keeps the files and conversations of its local sessions here.",
                app,
                &["local-agent-mode-sessions", "claude-code-sessions"],
                "The Claude app has no old local sessions.",
            )
        },
        group(
            "Claude app",
            "Website data of the Claude app",
            "The Claude app keeps its claude.ai sign-in and website data here.",
            app,
            &["Cookies", "Cookies-journal", "Local Storage", "Session Storage", "IndexedDB"],
            "The Claude app signs out of claude.ai.",
        ),
    ]
}

fn chatgpt<'a>(codex: &'a Path, support: &'a Path) -> Vec<Group<'a>> {
    let group = |program, title, summary, base, names: Vec<String>, effect| Group {
        app: App::ChatGpt,
        program,
        title,
        summary,
        private: false,
        preset: Preset::CleanSlate,
        base,
        names,
        effect,
    };
    // The databases contain the list of the conversations.
    let databases = list(codex).into_iter().filter(|n| n.contains(".sqlite"));
    let conversations =
        names(&["sessions", "archived_sessions", "session_index.jsonl"]).into_iter().chain(databases).collect();
    vec![
        Group {
            private: true,
            ..group(
                "Codex",
                "Conversations of Codex",
                "Codex keeps your conversations here as text, with file contents and command output.",
                codex,
                conversations,
                "The ChatGPT app and Codex have no old local conversations.",
            )
        },
        group(
            "Codex",
            "Prompt history of Codex",
            "Codex keeps the prompts that you typed.",
            codex,
            names(&["history.jsonl"]),
            "Codex has no old prompts.",
        ),
        group(
            "Codex",
            "Memory of Codex",
            "Codex keeps notes about you and your work.",
            codex,
            names(&["memories", "memories_v2"]),
            "Codex has no notes from old sessions.",
        ),
        group(
            "Codex",
            "Other session data of Codex",
            "Codex keeps pictures, logs and temporary files here.",
            codex,
            names(&["generated_images", "attachments", "log", "logs", "shell_snapshots", "sqlite", "tmp"]),
            "Codex starts without old session data.",
        ),
        Group {
            preset: Preset::Pick,
            ..group(
                "Codex",
                "Codex instructions for all projects",
                "Codex reads these files at the start of each session.",
                codex,
                names(&["AGENTS.md", "AGENTS.override.md"]),
                "Codex does not have your instructions.",
            )
        },
        group(
            "ChatGPT app",
            "Data of the ChatGPT app",
            "The ChatGPT app keeps its sign-in, its window settings and website data here.",
            support,
            names(&["com.openai.codex", "Codex", "OpenAI/Codex"]),
            "The ChatGPT app signs out and starts as on the first day.",
        ),
        Group {
            private: true,
            ..group(
                "ChatGPT Classic",
                "Data of ChatGPT Classic",
                "The older ChatGPT app keeps copies of your chats here.",
                support,
                names(&["com.openai.chat"]),
                "ChatGPT Classic signs out. Your chats stay in your ChatGPT account.",
            )
        },
    ]
}

pub fn scan(env: &Env, found: &mut Found) {
    let (desktop, support) = (env.desktop_dir(), env.app_support());
    for g in claude(&env.config_dir, &desktop).into_iter().chain(chatgpt(&env.codex_home, &support)) {
        let paths: Vec<PathBuf> = g.names.iter().map(|n| g.base.join(n)).filter(|p| p.exists()).collect();
        let (mut files, mut bytes) = (0, 0);
        for p in &paths {
            add_up(p, &mut files, &mut bytes);
        }
        if files == 0 {
            continue;
        }
        found.add(
            Finding::grant(Area::History, g.program, g.title)
                .apps(&[g.app])
                .summary(g.summary)
                .access(&[Access::KeepData])
                .reach(if g.private { Reach::Account } else { Reach::Item })
                .risk(if g.private { Risk::Medium } else { Risk::Low })
                .scope(g.program)
                .source(env.source(&paths[0], None))
                .detail("Size", format!("{} in {}", size(bytes), count(files, "file")))
                .auto(g.preset, paths.into_iter().map(|path| Action::MoveAway { path }).collect(), g.effect),
        );
    }
}
