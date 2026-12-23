mod support;

use deagent_core::model::{Action, App, Area, Finding, Kind, Preset, Report, Reset, Risk};
use deagent_core::settings::Settings;
use deagent_core::{Running, Session};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use support::{build_with, FakeMac, SECRET};

struct Test {
    mac: FakeMac,
    session: Session,
    _dir: tempfile::TempDir,
}

fn start() -> Test {
    start_with(true, true)
}

fn start_with(claude: bool, chatgpt: bool) -> Test {
    let dir = tempfile::tempdir().unwrap();
    // macOS temporary folders are behind a symbolic link.
    let base = fs::canonicalize(dir.path()).unwrap();
    let mac = build_with(&base, claude, chatgpt);
    let session = Session::new(mac.env.clone());
    Test { mac, session, _dir: dir }
}

impl Test {
    fn scan(&self) -> std::sync::Arc<Report> {
        self.session.scan(&|_| {})
    }

    /// All files of the fake Mac, without the backups.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn walk(dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.ends_with("DeAgent") || p.ends_with("Claude Cleaner") || p.ends_with("TCC.db") {
                    continue;
                }
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.insert(p.display().to_string(), fs::read(&p).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.mac.base, &mut out);
        out
    }
}

fn preset(f: &Finding) -> Option<Preset> {
    match f.reset {
        Reset::Auto { preset, .. } => Some(preset),
        _ => None,
    }
}

fn ids(r: &Report, max: Preset) -> Vec<String> {
    r.findings.iter().filter(|f| preset(f).is_some_and(|p| p <= max)).map(|f| f.id.clone()).collect()
}

fn titles(r: &Report, kind: Kind) -> BTreeSet<String> {
    r.findings.iter().filter(|f| f.kind == kind).map(|f| format!("{:?}/{}/{}", f.area, f.title, f.scope)).collect()
}

#[test]
fn a_scan_finds_each_area_and_no_other_apps() {
    let t = start();
    let r = t.scan();
    let areas: BTreeSet<Area> = r.findings.iter().filter(|f| f.kind == Kind::Grant).map(|f| f.area).collect();
    assert_eq!(areas.len(), 9);
    assert!(r.gaps.is_empty(), "{:?}", r.gaps);
    assert!(r.full_disk_access);
    let text = serde_json::to_string(&*r).unwrap();
    for other in ["zoom", "backup.tool", "Wi-Fi", "com.demo.sync", "evil", "/usr/bin/true"] {
        assert!(!text.contains(other), "{other}");
    }
    let unique: BTreeSet<_> = r.findings.iter().map(|f| &f.id).collect();
    assert_eq!(unique.len(), r.findings.len());
    for f in &r.findings {
        assert!(!f.summary.is_empty(), "{} has no summary", f.title);
    }
}

#[test]
fn a_report_never_contains_a_secret() {
    let t = start();
    let r = t.scan();
    let text = format!("{}{:#?}", serde_json::to_string(&*r).unwrap(), titles(&r, Kind::Grant));
    let at = text.find(SECRET).map(|i| &text[i.saturating_sub(200)..i + 20]);
    assert_eq!(at, None);
}

#[test]
fn a_reset_of_access_removes_the_access_and_keeps_the_limits() {
    let t = start();
    let before = t.scan();
    let out = t.session.reset(&ids(&before, Preset::Access)).unwrap();
    let bad: Vec<_> = out.results.iter().filter(|r| !r.ok).collect();
    assert!(bad.is_empty(), "{bad:?}");
    let after = t.scan();
    let left: Vec<_> = after.findings.iter().filter(|f| preset(f) == Some(Preset::Access)).map(|f| &f.title).collect();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(titles(&before, Kind::Protection), titles(&after, Kind::Protection));
    // Entries of the larger preset are still there.
    let count = |r: &Report| r.findings.iter().filter(|f| preset(f) == Some(Preset::CleanSlate)).count();
    assert_eq!(count(&before), count(&after));
}

#[test]
fn a_restore_brings_back_each_file_without_a_difference() {
    for max in [Preset::Access, Preset::CleanSlate, Preset::Pick] {
        let t = start();
        let files = t.files();
        let before = t.scan();
        let out = t.session.reset(&ids(&before, max)).unwrap();
        assert!(out.results.iter().all(|r| r.ok), "{:?}", out.results);
        assert_ne!(files, t.files());
        let back = t.session.restore(&out.backup_id).unwrap();
        assert!(back.iter().all(|r| r.ok), "{back:?}");
        let now = t.files();
        for (name, data) in &files {
            assert!(now.get(name) == Some(data), "{max:?}: {name} is different");
        }
        assert_eq!(files.len(), now.len());
        assert!(t.session.restore(&out.backup_id).is_err(), "a second restore must not run");
    }
}

#[test]
fn a_clean_slate_leaves_only_manual_entries_and_limits() {
    let t = start();
    let r = t.scan();
    t.session.reset(&ids(&r, Preset::CleanSlate)).unwrap();
    let after = t.scan();
    let auto: BTreeSet<_> = after.findings.iter().filter_map(preset).collect();
    assert_eq!(auto, BTreeSet::from([Preset::Pick]));
    // The hook that can block actions is still there.
    assert!(after.findings.iter().any(|f| f.title.contains("guard.py")));
    assert!(t.mac.env.home.join("Code/shop/.claude/settings.json").exists());
    assert!(fs::read_to_string(t.mac.env.home.join(".zshrc")).unwrap().contains("yolo"));
}

#[test]
fn an_open_claude_app_blocks_changes_to_its_files() {
    let t = start();
    let r = t.scan();
    *t.mac.tools.desktop_open.lock().unwrap() = true;
    let file = t.mac.env.desktop_dir().join("claude_desktop_config.json");
    let before = fs::read(&file).unwrap();
    let out = t.session.reset(&ids(&r, Preset::Access)).unwrap();
    assert!(out.results.iter().any(|r| !r.ok && r.message.as_ref().unwrap().contains("Quit it")));
    assert!(out.results.iter().any(|r| r.ok));
    assert_eq!(before, fs::read(&file).unwrap());
}

#[test]
fn a_restore_does_not_replace_newer_values() {
    let t = start();
    let r = t.scan();
    let out = t.session.reset(&ids(&r, Preset::CleanSlate)).unwrap();
    let new_skill = t.mac.env.config_dir.join("skills/new/SKILL.md");
    fs::create_dir_all(new_skill.parent().unwrap()).unwrap();
    fs::write(&new_skill, "new").unwrap();
    let results = t.session.restore(&out.backup_id).unwrap();
    assert!(results.iter().any(|r| !r.ok));
    assert_eq!(fs::read_to_string(&new_skill).unwrap(), "new");
}

#[test]
fn the_app_works_without_full_disk_access() {
    let t = start();
    fs::remove_dir_all(t.mac.env.app_support().join("com.apple.TCC")).unwrap();
    fs::remove_dir_all(t.mac.base.join("Library/Application Support/com.apple.TCC")).unwrap();
    let r = t.scan();
    assert!(!r.full_disk_access);
    assert_eq!(r.gaps.iter().filter(|g| g.needs_full_disk_access).count(), 2);
    let hidden: Vec<_> =
        r.findings.iter().filter(|f| f.title == "Permissions that are not visible").map(|f| f.id.clone()).collect();
    t.session.reset(&hidden).unwrap();
    let calls = t.mac.tools.calls.lock().unwrap();
    let done: BTreeSet<_> = calls.iter().filter_map(|c| c.strip_prefix("/usr/bin/tccutil reset All ")).collect();
    // macOS refuses the bundle ID of an app that is not installed.
    assert_eq!(
        done,
        BTreeSet::from([
            "com.anthropic.claudefordesktop",
            "com.openai.codex",
            "com.openai.chat",
            "com.openai.sky.CUAService"
        ])
    );
}

#[test]
fn a_backup_is_private_and_its_id_cannot_leave_the_folder() {
    use std::os::unix::fs::PermissionsExt;
    let t = start();
    let r = t.scan();
    let out = t.session.reset(&ids(&r, Preset::Access)).unwrap();
    let dir = t.mac.env.backups_dir().join(&out.backup_id);
    assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    // Moved files keep their mode. The private folder protects them.
    let is_copy = |n: &str| {
        n == "manifest.json"
            || n.ends_with(".claude.json")
            || n.ends_with("-settings.json")
            || n.ends_with(".toml")
            || n.ends_with(".rules")
    };
    for f in fs::read_dir(&dir).unwrap().flatten() {
        if is_copy(&f.file_name().to_string_lossy()) {
            assert_eq!(f.metadata().unwrap().permissions().mode() & 0o077, 0, "{:?}", f.path());
        }
    }
    for bad in ["", "..", "../..", "/", ".", "a"] {
        assert!(t.session.delete_backup(bad).is_err(), "{bad}");
        assert!(t.session.restore(bad).is_err(), "{bad}");
    }
    assert_eq!(t.session.backups().len(), 1);
    t.session.delete_backup(&out.backup_id).unwrap();
    assert!(t.session.backups().is_empty());
}

#[test]
fn a_file_that_is_not_json_becomes_a_gap_and_does_not_change() {
    let t = start();
    let file = t.mac.env.config_dir.join("settings.json");
    fs::write(&file, "{ not json").unwrap();
    let r = t.scan();
    assert_eq!(r.gaps.len(), 1);
    t.session.reset(&ids(&r, Preset::Access)).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "{ not json");
}

#[test]
fn unknown_ids_change_nothing() {
    let t = start();
    let files = t.files();
    assert!(t.session.reset(&["x".into()]).is_err());
    t.scan();
    assert!(t.session.reset(&["x".into()]).is_err());
    assert_eq!(files, t.files());
    assert!(t.session.backups().is_empty());
}

fn programs(r: &Report) -> Vec<&Finding> {
    r.findings.iter().filter(|f| f.area == Area::Programs).collect()
}

fn terminal_ids(r: &Report, app: App) -> Vec<String> {
    programs(r).iter().filter(|f| preset(f).is_some() && f.apps == [app]).map(|f| f.id.clone()).collect()
}

fn effect(f: &Finding) -> &str {
    match &f.reset {
        Reset::Auto { effect, .. } => effect,
        Reset::Manual { how, .. } => how,
        Reset::None => "",
    }
}

#[test]
fn each_installed_program_is_in_the_list_and_in_no_preset() {
    let t = start();
    let r = t.scan();
    let list: BTreeSet<_> = programs(&r).iter().map(|f| (f.title.as_str(), f.scope.as_str(), preset(f))).collect();
    assert_eq!(
        list,
        BTreeSet::from([
            ("Claude app", "Version 1.4.0", None),
            ("Claude Code for the terminal (standard installer)", "Version 2.1.0", Some(Preset::Pick)),
            ("Claude Code for the terminal (npm)", "Version 2.0.9", Some(Preset::Pick)),
            ("Claude Code for the terminal (Homebrew)", "Version 2.1.1", None),
            ("ChatGPT app", "Version 26.1201.0", None),
            ("ChatGPT Classic", "Version 1.2026.300", None),
            ("Codex Computer Use", "Version 1.0", None),
            ("Codex for the terminal (standard installer)", "Version 0.142.0", Some(Preset::Pick)),
            ("Codex for the terminal (Homebrew)", "Version 0.141.0", None),
        ])
    );
    assert!(programs(&r).iter().all(|f| f.kind == Kind::Note));
    assert!(programs(&r).iter().any(|f| effect(f).ends_with("brew uninstall --cask claude-code@latest")));
}

#[test]
fn the_removal_of_the_terminal_version_changes_only_its_files() {
    let t = start();
    let files = t.files();
    let link = t.mac.env.home.join(".nvm/versions/node/v22.0.0/bin/claude");
    let target = fs::read_link(&link).unwrap();
    let r = t.scan();
    // The Claude app can stay open, because it does not use these files.
    *t.mac.tools.desktop_open.lock().unwrap() = true;
    let out = t.session.reset(&terminal_ids(&r, App::Claude)).unwrap();
    assert!(out.results.iter().all(|r| r.ok), "{:?}", out.results);

    let now = t.files();
    let gone: BTreeSet<_> =
        files.keys().filter(|f| !now.contains_key(*f)).map(|f| f.rsplit("/Users/demo/").next().unwrap()).collect();
    assert_eq!(
        gone,
        BTreeSet::from([
            ".local/bin/claude",
            ".local/share/claude/versions/2.1.0",
            ".nvm/versions/node/v22.0.0/bin/claude",
            ".nvm/versions/node/v22.0.0/lib/node_modules/@anthropic-ai/claude-code/cli.js",
            ".nvm/versions/node/v22.0.0/lib/node_modules/@anthropic-ai/claude-code/package.json",
        ])
    );
    assert!(now.iter().all(|(name, data)| files.get(name) == Some(data)));
    let after = t.scan();
    assert_eq!(programs(&after).len(), programs(&r).len() - 2);
    assert_eq!(titles(&r, Kind::Grant), titles(&after, Kind::Grant));

    let back = t.session.restore(&out.backup_id).unwrap();
    assert!(back.iter().all(|r| r.ok), "{back:?}");
    assert_eq!(files, t.files());
    assert_eq!(fs::read_link(&link).unwrap(), target);
}

#[test]
fn a_program_tells_which_jobs_and_editors_need_it() {
    let t = start();
    fs::create_dir_all(
        t.mac.env.app_support().join("JetBrains/IntelliJIdea2026.1/plugins/claude-code-jetbrains-plugin"),
    )
    .unwrap();
    let r = t.scan();
    let caution = |part: &str| {
        let f = programs(&r).into_iter().find(|f| f.title.contains(part)).unwrap();
        f.details.iter().find(|d| d.label == "Caution").map(|d| d.value.clone()).unwrap_or_default()
    };
    let standard = caution("standard installer");
    assert!(standard.contains("com.demo.claude-nightly") && standard.contains("weekly report"), "{standard}");
    assert!(standard.contains("IntelliJIdea2026.1"));
    // The jobs use the path of the other copy.
    assert!(!caution("npm").contains("com.demo.claude-nightly"));
}

#[test]
fn a_command_that_the_user_made_is_never_removed() {
    let t = start();
    let command = t.mac.env.home.join(".local/bin/claude");
    fs::remove_file(&command).unwrap();
    fs::write(&command, "#!/bin/sh\nexec my-tool\n").unwrap();
    let r = t.scan();
    let f = programs(&r).into_iter().find(|f| f.source.as_ref().unwrap().path == command).unwrap();
    assert!(matches!(f.reset, Reset::Manual { .. }));
    t.session.reset(&ids(&r, Preset::Pick)).unwrap();
    assert!(command.exists());
}

#[test]
fn entries_that_the_code_tab_also_uses_have_a_mark() {
    let t = start();
    let r = t.scan();
    let shared = |title: &str| r.findings.iter().find(|f| f.title == title).unwrap_or_else(|| panic!("{title}")).shared;
    for title in [
        "Bash(python3:*)",
        "github",
        "Conversations and memory",
        "Instructions for all projects",
        "Bash(composer install)",
        "playwright",
        "2 skills",
    ] {
        assert!(shared(title), "{title}");
    }
    for title in [
        "Accessibility",
        "Claude Code sign-in as text",
        "Browser control at start",
        "Status line command",
        "Sessions of the Claude app",
        "Prompt history",
    ] {
        assert!(!shared(title), "{title}");
    }
    for title in ["git push …", "linear", "Conversations of Codex", "check.py", "ChatGPT sign-in as text", "api-docs"]
    {
        assert!(r.findings.iter().any(|f| f.title.contains(title) && f.shared), "{title}");
    }
    for title in ["Release notes", "Browser history", "ChatGPT sign-in", "Data of ChatGPT Classic"] {
        assert!(!shared(title), "{title}");
    }
    fs::remove_dir_all(t.mac.base.join("Applications/Claude.app")).unwrap();
    fs::remove_dir_all(t.mac.base.join("Applications/ChatGPT.app")).unwrap();
    let without = t.scan();
    assert!(without.findings.iter().all(|f| !f.shared));
}

#[test]
fn sessions_of_the_app_and_the_terminal_are_different() {
    let t = start();
    assert_eq!(t.session.running(), Running { terminal_sessions: 1, ..Running::default() });
    *t.mac.tools.desktop_open.lock().unwrap() = true;
    *t.mac.tools.chatgpt_open.lock().unwrap() = true;
    assert_eq!(
        t.session.running(),
        Running { claude_app: true, app_sessions: 1, terminal_sessions: 1, chatgpt_app: true, codex_sessions: 0 }
    );
    *t.mac.tools.codex_runs.lock().unwrap() = true;
    assert_eq!(t.session.running().codex_sessions, 1);
}

fn find<'a>(r: &'a Report, title: &str) -> &'a Finding {
    r.findings.iter().find(|f| f.title == title).unwrap_or_else(|| panic!("{title}"))
}

#[test]
fn a_report_knows_which_assistants_are_on_the_mac() {
    assert_eq!(start().scan().apps, [App::Claude, App::ChatGpt]);
    for (t, one) in [(start_with(true, false), App::Claude), (start_with(false, true), App::ChatGpt)] {
        let r = t.scan();
        assert_eq!(r.apps, [one]);
        for f in &r.findings {
            assert_eq!(f.apps, [one], "{} in {:?}", f.title, f.area);
        }
        // The terminal gives its access to each assistant that it starts.
        let through = r.findings.iter().find(|f| f.group == "Through your terminal or editor").unwrap();
        assert!(through.summary.contains(one.coder()), "{}", through.summary);
    }
    let r = start().scan();
    let through = r.findings.iter().find(|f| f.group == "Through your terminal or editor").unwrap();
    assert_eq!(through.apps, [App::Claude, App::ChatGpt]);

    let empty = start_with(false, false);
    let r = empty.scan();
    assert!(r.apps.is_empty() && r.findings.is_empty(), "{:?}", r.findings);
}

#[test]
fn codex_settings_have_the_correct_risk() {
    let t = start_with(false, true);
    let r = t.scan();
    for (title, risk) in [
        ("Full access at start", Risk::High),
        ("No questions at start", Risk::High),
        ("Automatic review in place of you", Risk::Medium),
        ("python3 …", Risk::High),
        ("Apps without a question (2)", Risk::High),
        ("ChatGPT can unlock this Mac", Risk::High),
        ("Network for all commands", Risk::Medium),
        ("api.github.com", Risk::Low),
    ] {
        assert_eq!(find(&r, title).risk, risk, "{title}");
    }
    let limits: BTreeSet<_> =
        r.findings.iter().filter(|f| f.kind == Kind::Protection).map(|f| f.title.as_str()).collect();
    for title in [
        "Codex can only read files",
        "1 blocked command",
        "1 command with a question",
        "1 blocked app",
        "1 limited website",
    ] {
        assert!(limits.contains(title), "{title} in {limits:?}");
    }
    // Codex makes these copies of projects itself.
    assert!(!serde_json::to_string(&*r).unwrap().contains("worktrees"));
}

#[test]
fn a_reset_of_codex_keeps_the_other_settings_and_comments() {
    let t = start_with(false, true);
    let r = t.scan();
    let out = t.session.reset(&ids(&r, Preset::CleanSlate)).unwrap();
    assert!(out.results.iter().all(|r| r.ok), "{:?}", out.results);
    let file = t.mac.env.codex_home.join("config.toml");
    let text = fs::read_to_string(&file).unwrap();
    for part in [
        "# My Codex settings",
        "# the fast one",
        "approvals_reviewer = \"user\" # less work",
        "\"com.apple.Passwords\" = \"deny\"",
        "EDITOR = \"vim\"",
        "check.py",
        "trust_level = \"untrusted\"",
    ] {
        assert!(text.contains(part), "{part} is not in\n{text}");
    }
    for part in [
        "never",
        "danger-full-access",
        "mcp_servers",
        "\"trusted\"",
        "com.apple.Notes",
        "Glass.aiff",
        "gateway",
        SECRET,
    ] {
        assert!(!text.contains(part), "{part} is in\n{text}");
    }
    let rules = fs::read_to_string(t.mac.env.codex_home.join("rules/default.rules")).unwrap();
    assert_eq!(
        rules,
        "# Codex writes the first lines\n\n# My own rules\nprefix_rule(pattern=[\"git\", \"commit\"], decision=\"prompt\")\nprefix_rule(pattern=[\"rm\"], decision=\"forbidden\")\n"
    );
    // A project file can belong to other people.
    assert!(t.mac.env.home.join("Code/api/.codex/config.toml").exists());

    // A newer change in the file stays, and all other entries come back.
    fs::write(&file, text.replace("gpt-5.5-codex", "newer")).unwrap();
    let back = t.session.restore(&out.backup_id).unwrap();
    assert!(back.iter().all(|r| r.ok), "{back:?}");
    assert!(fs::read_to_string(&file).unwrap().contains("model = \"newer\""));
    // macOS permissions and Keychain items cannot come back.
    let can_return = |r: &Report| -> BTreeSet<String> {
        r.findings
            .iter()
            .filter(|f| !matches!(&f.reset, Reset::Auto { actions, .. } if !actions.iter().all(Action::can_undo)))
            .map(|f| format!("{:?}/{}/{}", f.area, f.title, f.scope))
            .collect()
    };
    let (before, after) = (can_return(&r), can_return(&t.scan()));
    let lost: Vec<_> = before.symmetric_difference(&after).collect();
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn an_open_chatgpt_app_blocks_moves_but_not_settings() {
    let t = start();
    let r = t.scan();
    *t.mac.tools.chatgpt_open.lock().unwrap() = true;
    let pick: Vec<String> = [
        "Conversations of Codex",
        "Full access at start",
        "Data of the ChatGPT app",
        "Conversations and memory",
        "Codex for the terminal (standard installer)",
    ]
    .iter()
    .map(|title| find(&r, title).id.clone())
    .collect();
    let out = t.session.reset(&pick).unwrap();
    let blocked: BTreeSet<_> = out.results.iter().filter(|r| !r.ok).map(|r| r.title.as_str()).collect();
    assert_eq!(blocked, BTreeSet::from(["Conversations of Codex", "Data of the ChatGPT app"]));
    assert!(out.results.iter().filter(|r| !r.ok).all(|r| r
        .message
        .as_ref()
        .unwrap()
        .contains("The ChatGPT app is open")));
}

#[test]
fn the_removal_of_codex_from_the_terminal_keeps_its_settings() {
    let t = start();
    let files = t.files();
    let r = t.scan();
    let out = t.session.reset(&terminal_ids(&r, App::ChatGpt)).unwrap();
    assert!(out.results.iter().all(|r| r.ok), "{:?}", out.results);
    let now = t.files();
    let gone: Vec<_> = files.keys().filter(|f| !now.contains_key(*f)).collect();
    assert!(
        !gone.is_empty() && gone.iter().all(|f| f.contains("/packages/standalone/") || f.contains("/.local/bin/codex")),
        "{gone:?}"
    );
    assert!(t.mac.env.codex_home.join("config.toml").exists());
    t.session.restore(&out.backup_id).unwrap();
    assert_eq!(files, t.files());
}

#[test]
fn the_app_never_touches_the_locked_use_plugin() {
    let t = start();
    let r = t.scan();
    let f = find(&r, "ChatGPT can unlock this Mac");
    assert!(matches!(f.reset, Reset::Manual { .. }));
    let app = programs(&r).into_iter().find(|f| f.title == "ChatGPT app").unwrap();
    assert!(app.details.iter().any(|d| d.label == "Caution" && d.value.contains("Locked Use")));
    let all: Vec<String> = r.findings.iter().map(|f| f.id.clone()).collect();
    t.session.reset(&all).unwrap();
    assert!(f.source.as_ref().unwrap().path.exists());
}

#[test]
fn backups_from_the_old_app_name_still_work() {
    let t = start();
    let files = t.files();
    let r = t.scan();
    let out = t.session.reset(&ids(&r, Preset::CleanSlate)).unwrap();
    // The old app used a different folder and did not save the list of files.
    let old = t.mac.env.old_backups_dir();
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::rename(t.mac.env.backups_dir(), &old).unwrap();
    let manifest = old.join(&out.backup_id).join("manifest.json");
    let text = fs::read_to_string(&manifest).unwrap();
    let (new, before) = (t.mac.env.backups_dir().display().to_string(), old.display().to_string());
    let mut v: serde_json::Value = serde_json::from_str(&text.replace(&new, &before)).unwrap();
    v.as_object_mut().unwrap().remove("files").unwrap();
    fs::write(&manifest, v.to_string()).unwrap();

    assert_eq!(t.session.backups().len(), 1);
    let back = t.session.restore(&out.backup_id).unwrap();
    assert!(back.iter().all(|r| r.ok), "{back:?}");
    assert_eq!(files.keys().collect::<Vec<_>>(), t.files().keys().collect::<Vec<_>>());
    assert_eq!(titles(&r, Kind::Protection), titles(&t.scan(), Kind::Protection));
    t.session.delete_backup(&out.backup_id).unwrap();
    assert!(t.session.backups().is_empty());
}

#[test]
fn external_disks_are_only_in_the_scan_after_the_user_asks() {
    let t = start();
    let disk = t.mac.base.join("Volumes/Archive");
    for project in ["old-shop", "2026-01-01.backup/old-shop"] {
        let dir = disk.join(project).join(".claude");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("settings.json"), r#"{"permissions":{"allow":["Bash(rm:*)"]}}"#).unwrap();
    }
    let on_disk = |r: &Report| r.findings.iter().filter(|f| f.scope.contains("Volumes/Archive")).count();
    assert_eq!(on_disk(&t.scan()), 0);
    t.session.save_settings(&Settings { external_disks: true, ..Settings::default() }).unwrap();
    // The copy that Time Machine made is not a project.
    assert_eq!(on_disk(&t.scan()), 1);
    // Without Full Disk Access, the scan does not touch the disk.
    fs::remove_dir_all(t.mac.env.app_support().join("com.apple.TCC")).unwrap();
    fs::remove_dir_all(t.mac.base.join("Library/Application Support/com.apple.TCC")).unwrap();
    assert_eq!(on_disk(&t.scan()), 0);
}

#[test]
fn old_backups_go_away_only_after_the_user_asks() {
    let t = start();
    let r = t.scan();
    let new = t.session.reset(&ids(&r, Preset::Access)).unwrap().backup_id;
    let folder = t.mac.env.backups_dir();
    let manifest = fs::read(folder.join(&new).join("manifest.json")).unwrap();
    // The last folder is not a backup of this app, so it must stay.
    for name in ["20200101120000", "20200101120000-1", "2020"] {
        fs::create_dir_all(folder.join(name)).unwrap();
        fs::write(folder.join(name).join("manifest.json"), &manifest).unwrap();
    }
    assert!(t.session.backups_size() > manifest.len() as u64 * 3);
    assert_eq!(t.session.delete_old_backups(), 0);
    t.session.save_settings(&Settings { keep_backups_days: Some(30), ..Settings::default() }).unwrap();
    assert_eq!(t.session.delete_old_backups(), 2);
    let left: BTreeSet<_> =
        fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    assert_eq!(left, BTreeSet::from(["2020".to_string(), new]));
}
