//! A Mac in a folder, with all types of access for Claude and ChatGPT. The tests and the
//! browser preview use it. It never touches the real Mac.
#![allow(dead_code)]

use deagent_core::env::{Env, Output, Runner};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Each secret in the fixture contains this text. A report must not.
pub const SECRET: &str = "hunter2-do-not-show";

pub struct FakeMac {
    pub base: PathBuf,
    pub env: Env,
    pub tools: Arc<FakeTools>,
}

/// Acts like `tccutil`, `security`, `ps` and `crontab` for the fake Mac.
pub struct FakeTools {
    base: PathBuf,
    keychain: Mutex<Vec<(&'static str, &'static str)>>,
    /// The command lines in the cron table
    crontab: Mutex<Vec<&'static str>>,
    pub desktop_open: Mutex<bool>,
    pub chatgpt_open: Mutex<bool>,
    /// `true` if a session of the `codex` command runs
    pub codex_runs: Mutex<bool>,
    pub calls: Mutex<Vec<String>>,
}

impl FakeTools {
    fn databases(&self) -> [PathBuf; 2] {
        let tail = "Library/Application Support/com.apple.TCC/TCC.db";
        [self.base.join("Users/demo").join(tail), self.base.join(tail)]
    }
}

impl Runner for FakeTools {
    fn run(&self, program: &str, args: &[&str]) -> std::io::Result<Output> {
        self.calls.lock().unwrap().push(format!("{program} {}", args.join(" ")));
        let mut ok = true;
        let mut stdout = String::new();
        match (program, args) {
            ("/bin/ps", _) => {
                stdout.push_str("/sbin/launchd\n/Users/demo/.local/share/claude/versions/2.1.0\n");
                if *self.desktop_open.lock().unwrap() {
                    stdout.push_str("/Applications/Claude.app/Contents/MacOS/Claude\n/Users/demo/Library/Application Support/Claude/claude-code/2.1.5/claude.app/Contents/MacOS/claude\n");
                }
                if *self.chatgpt_open.lock().unwrap() {
                    stdout.push_str("/Applications/ChatGPT.app/Contents/MacOS/ChatGPT\n/Applications/ChatGPT.app/Contents/Resources/codex\n");
                }
                if *self.codex_runs.lock().unwrap() {
                    stdout.push_str(
                        "/Users/demo/.codex/packages/standalone/releases/0.142.0-aarch64-apple-darwin/bin/codex\n",
                    );
                }
            }
            ("/usr/bin/security", ["dump-keychain"]) => {
                for (service, account) in self.keychain.lock().unwrap().iter() {
                    stdout.push_str(&format!(
                        "keychain: \"login\"\nclass: \"genp\"\nattributes:\n    \"acct\"<blob>=\"{account}\"\n    \"svce\"<blob>=\"{service}\"\n"
                    ));
                }
            }
            ("/usr/bin/security", ["delete-generic-password", "-s", service, ..]) => {
                let mut items = self.keychain.lock().unwrap();
                let before = items.len();
                items.retain(|(s, _)| s != service);
                ok = items.len() < before;
            }
            ("/usr/bin/tccutil", ["reset", service, client]) => {
                for db in self.databases().iter().filter(|d| d.exists()) {
                    let db = Connection::open(db).unwrap();
                    db.execute(
                        "DELETE FROM access WHERE client = ?1 AND (?2 = 'All' OR service = 'kTCCService' || ?2)",
                        params![client, service],
                    )
                    .unwrap();
                }
            }
            ("/usr/bin/crontab", ["-l"]) => {
                stdout.push_str(&self.crontab.lock().unwrap().join("\n"));
            }
            _ => {}
        }
        Ok(Output { ok, stdout, stderr: String::new() })
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn link(at: &Path, to: &Path) {
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(to, at).unwrap();
}

fn write_json(path: &Path, value: &Value) {
    write(path, &(serde_json::to_string_pretty(value).unwrap() + "\n"));
}

fn permissions(db: &Path, rows: &[(&str, &str, i64, i64, &str)]) {
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    let db = Connection::open(db).unwrap();
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS access (service TEXT NOT NULL, client TEXT NOT NULL, client_type INTEGER NOT NULL,
         auth_value INTEGER NOT NULL, auth_reason INTEGER NOT NULL, auth_version INTEGER NOT NULL,
         indirect_object_identifier TEXT NOT NULL DEFAULT 'UNUSED')",
    )
    .unwrap();
    for (service, client, is_path, auth, target) in rows {
        db.execute(
            "INSERT INTO access VALUES ('kTCCService' || ?1, ?2, ?3, ?4, 4, 1, ?5)",
            params![service, client, is_path, auth, target],
        )
        .unwrap();
    }
}

fn app_info(id: &str, version: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>\n")
}

/// A Mac with the two assistants.
pub fn build(base: &Path) -> FakeMac {
    build_with(base, true, true)
}

pub fn build_with(base: &Path, claude: bool, chatgpt: bool) -> FakeMac {
    let home = base.join("Users/demo");
    fs::create_dir_all(&home).unwrap();
    let tcc = "Library/Application Support/com.apple.TCC/TCC.db";
    permissions(&home.join(tcc), &[("Camera", "us.zoom.xos", 0, 2, "UNUSED")]);
    permissions(
        &base.join(tcc),
        &[
            ("SystemPolicyAllFiles", "com.apple.Terminal", 0, 2, "UNUSED"),
            ("SystemPolicyAllFiles", "com.backup.tool", 0, 2, "UNUSED"),
        ],
    );
    write(&base.join("Applications/Zoom.app/Contents/Info.plist"), &app_info("us.zoom.xos", "6.0"));
    write(&home.join(".zshrc"), "export PATH=$PATH:~/bin\n");
    let mut keychain = vec![("Wi-Fi", "home")];
    let mut crontab = vec!["5 5 * * * /usr/bin/true"];
    if claude {
        add_claude(base, &home);
        keychain.extend([
            ("Claude Code-credentials", "demo"),
            ("Claude Safe Storage", "Claude Key"),
            ("anthropic-script", "demo"),
        ]);
        crontab.push("0 9 * * 1 /Users/demo/.local/bin/claude -p \"weekly report\"");
    }
    if chatgpt {
        add_chatgpt(base, &home);
        keychain.extend([
            ("Codex Auth", "cli|0a1b2c"),
            ("Codex MCP Credentials", "linear|0a1b"),
            ("Codex Safe Storage", "Codex Key"),
            ("openai-notes", "demo"),
        ]);
        crontab.push("0 7 * * * /Users/demo/.local/bin/codex exec \"check the logs\"");
    }
    let tools = Arc::new(FakeTools {
        base: base.to_path_buf(),
        keychain: Mutex::new(keychain),
        crontab: Mutex::new(crontab),
        desktop_open: Mutex::new(false),
        chatgpt_open: Mutex::new(false),
        codex_runs: Mutex::new(false),
        calls: Mutex::new(Vec::new()),
    });
    FakeMac { base: base.to_path_buf(), env: Env::sandbox(base, tools.clone()), tools }
}

fn append(path: &Path, text: &str) {
    write(path, &(fs::read_to_string(path).unwrap_or_default() + text));
}

fn add_claude(base: &Path, home: &Path) {
    let claude = home.join(".claude");
    let support = home.join("Library/Application Support");
    let app = support.join("Claude");
    let at = |p: &str| home.join(p).to_string_lossy().into_owned();
    let secret = |p: &str| format!("{p}{SECRET}");
    const DESKTOP: &str = "com.anthropic.claudefordesktop";

    // macOS permissions
    let tcc = "Library/Application Support/com.apple.TCC/TCC.db";
    permissions(
        &home.join(tcc),
        &[
            ("SystemPolicyDocumentsFolder", DESKTOP, 0, 2, "UNUSED"),
            ("SystemPolicyDownloadsFolder", DESKTOP, 0, 2, "UNUSED"),
            ("Microphone", DESKTOP, 0, 2, "UNUSED"),
            ("Camera", DESKTOP, 0, 0, "UNUSED"),
            ("Calendar", DESKTOP, 0, 0, "UNUSED"),
            ("AppleEvents", DESKTOP, 0, 2, "com.apple.finder"),
            ("AppleEvents", "com.apple.Terminal", 0, 2, "com.apple.systemevents"),
            ("SystemPolicyDocumentsFolder", &at(".local/share/claude/versions/2.1.0"), 1, 2, "UNUSED"),
        ],
    );
    permissions(
        &base.join(tcc),
        &[("Accessibility", DESKTOP, 0, 2, "UNUSED"), ("ScreenCapture", DESKTOP, 0, 2, "UNUSED")],
    );

    // Claude Code
    let mut projects = serde_json::Map::new();
    for name in ["shop", "website", "notes", "api", "design-system", "invoice-tool", "game", "old-demo"] {
        projects.insert(
            at(&format!("Code/{name}")),
            json!({
                "allowedTools": if name == "api" { json!(["Bash(npm test)", "Edit"]) } else { json!([]) },
                "mcpServers": if name == "shop" { json!({"shop-db": {"command": "/usr/local/bin/pg-mcp", "args": ["--password", SECRET, "shop"]}}) } else { json!({}) },
                "enabledMcpjsonServers": if name == "website" { json!(["playwright"]) } else { json!([]) },
                "hasTrustDialogAccepted": name != "game",
                "hasClaudeMdExternalIncludesApproved": name == "notes",
                "hasClaudeMdExternalIncludesWarningShown": name == "notes",
                "lastCost": 0.1
            }),
        );
        if name != "old-demo" {
            fs::create_dir_all(home.join("Code").join(name)).unwrap();
        }
    }
    projects.insert(at(""), json!({"allowedTools": [], "hasTrustDialogAccepted": true}));
    write_json(
        &home.join(".claude.json"),
        &json!({
            "numStartups": 412,
            "theme": "dark",
            "customApiKeyResponses": {"approved": [secret("sk-")], "rejected": []},
            "projects": projects,
            "claudeInChromeDefaultEnabled": true,
            "claudeAiMcpEverConnected": ["Gmail", "Google Drive", "Linear"],
            "oauthAccount": {"emailAddress": "demo@example.com", "organizationName": "Demo", "accountUuid": "0"},
            "primaryApiKey": secret("sk-ant-REDACTED"),
            "mcpServers": {
                "github": {"type": "http", "url": format!("https://user:{SECRET}@api.example.com/mcp?token={SECRET}"), "headers": {"Authorization": secret("Bearer ")}},
                "filesystem": {"type": "stdio", "command": "npx", "args": ["-y", "@demo/filesystem", at("")], "env": {"API_TOKEN": SECRET}}
            }
        }),
    );
    write_json(
        &claude.join("settings.json"),
        &json!({
            "permissions": {
                "allow": ["Bash(git status:*)", "Bash(npm run *)", "Bash(python3:*)", "Bash(git push:*)", "Read(~/Documents/**)", "WebFetch(domain:docs.rs)", "WebSearch", "mcp__github__create_issue", "mcp__computer-use__screenshot"],
                "deny": ["Read(~/.ssh/**)", "Read(**/.env)", "Bash(sudo:*)"],
                "ask": ["Bash(git commit:*)"],
                "additionalDirectories": ["~/Code/shared"],
                "defaultMode": "bypassPermissions"
            },
            "model": "opus",
            "env": {"DEPLOY_TOKEN": SECRET, "HTTPS_PROXY": format!("http://me:{SECRET}@proxy.example.com:8080"), "EDITOR": "vim"},
            "hooks": {
                "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "python3 ~/.claude/hooks/guard.py"}]}],
                "Stop": [{"hooks": [{"type": "command", "command": format!("say done --token {SECRET}")}]}],
                "Notification": [{"hooks": [{"type": "command", "command": format!("say done --token {SECRET}")}]}]
            },
            "statusLine": {"type": "command", "command": "~/.claude/statusline.sh"},
            "enabledPlugins": {"reviewer@tools": true, "old@tools": false},
            "extraKnownMarketplaces": {"tools": {"source": {"source": "github", "repo": "demo/tools"}}},
            "sandbox": {"enabled": true, "excludedCommands": ["docker"], "filesystem": {"allowWrite": ["~/Library/Caches"], "denyRead": ["~/.aws", "~/.ssh"]}, "network": {"allowedDomains": ["github.com"]}},
            "remoteControlAtStartup": true,
            "skipDangerousModePermissionPrompt": true
        }),
    );
    write(&claude.join("CLAUDE.md"), "Write short answers.\n");
    write(&claude.join("skills/release/SKILL.md"), "---\nname: release\nallowed-tools: Bash(git *)\n---\nDo it.\n");
    write(&claude.join("skills/review/SKILL.md"), "---\nname: review\n---\nLook.\n");
    write(&claude.join("agents/tester.md"), "---\nname: tester\n---\nTest.\n");
    write(&claude.join("scheduled-tasks/morning-mail/SKILL.md"), "---\nname: morning-mail\n---\nRead mail.\n");
    write_json(
        &claude.join("plugins/installed_plugins.json"),
        &json!({"version": 2, "plugins": {"reviewer@tools": [{"scope": "user", "version": "1.2.0"}]}}),
    );
    write(&claude.join("projects/-Users-demo-Code-shop/a.jsonl"), &"{\"type\":\"user\"}\n".repeat(90_000));
    write(&claude.join("projects/-Users-demo-Code-shop/memory/MEMORY.md"), "- a\n");
    write(&claude.join("history.jsonl"), &"{\"display\":\"hi\"}\n".repeat(900));
    write(&claude.join("file-history/s1/a@v1"), "old");
    write(&claude.join("shell-snapshots/s.sh"), "alias a=b\n");
    write(&claude.join(".credentials.json"), &format!("{{\"token\":\"{SECRET}\"}}"));

    // Projects
    write_json(
        &home.join("Code/shop/.claude/settings.json"),
        &json!({"permissions": {"allow": ["Bash(php artisan *)"], "deny": ["Edit(/config/**)"]}}),
    );
    write_json(
        &home.join("Code/shop/.claude/settings.local.json"),
        &json!({"permissions": {"allow": ["Bash(composer install)", "Bash(rm -rf storage/*)", "Edit(src/**)"], "defaultMode": "acceptEdits"}, "enableAllProjectMcpServers": true}),
    );
    write_json(
        &home.join("Code/website/.mcp.json"),
        &json!({"mcpServers": {"playwright": {"command": "npx", "args": ["@playwright/mcp@latest"]}}}),
    );
    write(&home.join("Code/website/.claude/skills/deploy/SKILL.md"), "Deploy.\n");
    write_json(
        &home.join("Code/node/node_modules/pkg/.claude/settings.json"),
        &json!({"permissions": {"allow": ["Bash(evil)"]}}),
    );

    // Claude app
    write_json(
        &app.join("claude_desktop_config.json"),
        &json!({
            "mcpServers": {"notes": {"command": "uvx", "args": ["notes-mcp", format!("--api-key={SECRET}")]}},
            "preferences": {
                "menuBarEnabled": true,
                "localAgentModeTrustedFolders": [at("Documents"), at("Code/invoice-tool")],
                "routineFolderGrants": {"task-1": [{"path": at("Downloads"), "mode": "rw"}]},
                "remoteChatFolderGrants": {},
                "allowAllBrowserActions": true,
                "bypassPermissionsModeEnabled": true,
                "bypassPermissionsOptInByAccount": {"0": false},
                "chicagoEnabled": true,
                "chicagoAlwaysAllowedApps": {"0": [{"bundleId": "com.apple.Notes", "displayName": "Notes"}, {"bundleId": "com.apple.finder", "displayName": "Finder"}]},
                "launchPreviewAllowedOrigins": ["https://example.com"],
                "sidebarMode": "code"
            }
        }),
    );
    write_json(&app.join("config.json"), &json!({"scale": 0, "oauth:tokenCache": SECRET, "locale": "en-US"}));
    write_json(
        &app.join("Claude Extensions/ant.dir.demo.files/manifest.json"),
        &json!({"name": "files", "display_name": "Filesystem", "version": "0.2.0", "server": {"type": "node"}}),
    );
    write_json(
        &app.join("Claude Extensions Settings/ant.dir.demo.files.json"),
        &json!({"isEnabled": true, "userConfig": {"allowed_directories": [at("Desktop"), at("Documents")], "key": SECRET}}),
    );
    write(&app.join("local-agent-mode-sessions/a/b/session.json"), &"x".repeat(300_000));
    write(&app.join("Cookies"), "cookie");

    // Browsers, editors and jobs
    write_json(
        &support.join("Google/Chrome/NativeMessagingHosts/com.anthropic.claude_browser_extension.json"),
        &json!({"name": "com.anthropic.claude_browser_extension", "path": "/Applications/Claude.app/Contents/Helpers/chrome-native-host"}),
    );
    write(&support.join("Google/Chrome/Default/Extensions/fcoeoabgfenejglbffodgkkbkcdhcgfn/1.0/manifest.json"), "{}");
    write(&home.join(".vscode/extensions/anthropic.claude-code-2.1.0/package.json"), "{}");
    let job = |label: &str, program: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>Label</key><string>{label}</string><key>ProgramArguments</key><array><string>{program}</string><string>-p</string><string>Tidy up</string></array></dict></plist>\n"
        )
    };
    write(
        &home.join("Library/LaunchAgents/com.demo.claude-nightly.plist"),
        &job("com.demo.claude-nightly", "/Users/demo/.local/bin/claude"),
    );
    write(&home.join("Library/LaunchAgents/com.demo.sync.plist"), &job("com.demo.sync", "/usr/bin/rsync"));
    append(
        &home.join(".zshrc"),
        &format!("alias yolo='claude --dangerously-skip-permissions'\nexport ANTHROPIC_API_KEY={SECRET}\n"),
    );

    // Installed programs
    write(
        &base.join("Applications/Claude.app/Contents/Info.plist"),
        &app_info("com.anthropic.claudefordesktop", "1.4.0"),
    );
    write(&app.join("claude-code/2.1.5/claude.app/Contents/MacOS/claude"), "the copy of the Claude app");
    write(&home.join(".local/share/claude/versions/2.1.0"), &"program".repeat(400_000));
    link(&home.join(".local/bin/claude"), &home.join(".local/share/claude/versions/2.1.0"));
    let node = home.join(".nvm/versions/node/v22.0.0");
    write_json(
        &node.join("lib/node_modules/@anthropic-ai/claude-code/package.json"),
        &json!({"name": "@anthropic-ai/claude-code", "version": "2.0.9"}),
    );
    write(&node.join("lib/node_modules/@anthropic-ai/claude-code/cli.js"), "// claude\n");
    link(&node.join("bin/claude"), Path::new("../lib/node_modules/@anthropic-ai/claude-code/cli.js"));
    write(&node.join("lib/node_modules/npm/package.json"), "{}");
    link(&node.join("bin/npm"), Path::new("../lib/node_modules/npm/package.json"));
    let brew = base.join("opt/homebrew");
    write(&brew.join("Caskroom/claude-code@latest/2.1.1/claude"), "program");
    link(&brew.join("bin/claude"), &brew.join("Caskroom/claude-code@latest/2.1.1/claude"));
}

fn add_chatgpt(base: &Path, home: &Path) {
    let codex = home.join(".codex");
    let support = home.join("Library/Application Support");
    let at = |p: &str| home.join(p).to_string_lossy().into_owned();

    // macOS permissions
    const APP: &str = "com.openai.codex";
    const HELPER: &str = "com.openai.sky.CUAService";
    let tcc = "Library/Application Support/com.apple.TCC/TCC.db";
    permissions(
        &home.join(tcc),
        &[
            ("SystemPolicyDesktopFolder", APP, 0, 2, "UNUSED"),
            ("SystemPolicyDocumentsFolder", APP, 0, 2, "UNUSED"),
            ("Microphone", APP, 0, 2, "UNUSED"),
            ("AppleEvents", APP, 0, 0, "com.apple.finder"),
            ("Microphone", "com.openai.chat", 0, 2, "UNUSED"),
        ],
    );
    permissions(
        &base.join(tcc),
        &[
            ("Accessibility", HELPER, 0, 2, "UNUSED"),
            ("ScreenCapture", HELPER, 0, 2, "UNUSED"),
            ("SystemPolicyAllFiles", APP, 0, 2, "UNUSED"),
        ],
    );

    // Codex settings
    let config = r#"# My Codex settings
model = "gpt-5.5-codex"          # the fast one
approval_policy = "never"
sandbox_mode = "danger-full-access"
approvals_reviewer = "auto_review" # less work
web_search = "live"
notify = ["python3", "@HOME/bin/ping.py", "--token", "@SECRET"]

[features]
remote_control = true
chronicle = true
memories = true

[sandbox_workspace_write]
network_access = true
writable_roots = [
  "~/Library/Caches",  # build files
  "@HOME",
]

[projects."@HOME/Code/shop"]
trust_level = "trusted"

[projects."@HOME/Code/api"]
trust_level = "trusted"

[projects."@HOME/Code/game"]
trust_level = "untrusted"

# Servers
[mcp_servers.linear]
url = "https://user:@SECRET@mcp.example.com/mcp?key=@SECRET"
bearer_token_env_var = "LINEAR_TOKEN"
http_headers = { Authorization = "@SECRET" }
default_tools_approval_mode = "approve"

[mcp_servers.database]
command = "npx"
args = ["-y", "db-mcp", "--password", "@SECRET"]

[mcp_servers.database.env]
DB_PASSWORD = "@SECRET"

[mcp_servers.database.tools.query]
approval_mode = "approve"

[mcp_servers.old]
command = "old-mcp"
enabled = false

[apps.gmail.tools.send_mail]
approval_mode = "approve"

[computer_use.macos.bundle_ids]
"com.apple.Notes" = "allow"
"com.apple.mail" = "allow"
"com.apple.Passwords" = "deny"

[browser_use]
allow_history_access = true

[browser_use.default_origin_policy]
access = "allow"

[browser_use.origins."https://github.com"]
access = "allow"
uploads = "allow"

[browser_use.origins."https://bank.example.com"]
access = "deny"

[permissions.build.filesystem]
"~/Code" = "write"
"~/.ssh" = "deny"

[permissions.build.network]
enabled = true

[permissions.build.network.domains]
"example.com" = "allow"

[plugins."github@openai-curated"]
enabled = true

[plugins."old@openai-curated"]
enabled = false

[marketplaces.team]
source = "https://user:@SECRET@git.example.com/plugins"

[[hooks.PreToolUse]]
matcher = "Bash"

[[hooks.PreToolUse.hooks]]
type = "command"
command = "python3 ~/.codex/hooks/check.py"

[[hooks.Stop]]

[[hooks.Stop.hooks]]
type = "command"
command = "afplay /System/Library/Sounds/Glass.aiff" # the end

[shell_environment_policy.set]
NPM_TOKEN = "@SECRET"
EDITOR = "vim"

[model_providers.gateway]
name = "Company gateway"
base_url = "https://ai.example.com/v1"
experimental_bearer_token = "@SECRET"
"#;
    let fill = |text: &str| text.replace("@HOME", &at("")[..at("").len() - 1]).replace("@SECRET", SECRET);
    write(&codex.join("config.toml"), &fill(config));
    write(&codex.join("careful.config.toml"), "sandbox_mode = \"read-only\"\n");
    write_json(
        &codex.join("hooks.json"),
        &json!({"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "~/bin/welcome.sh"}]}]}}),
    );
    write(
        &codex.join("rules/default.rules"),
        r#"# Codex writes the first lines
prefix_rule(pattern=["git", "push"], decision="allow")
prefix_rule(pattern=["python3"], decision="allow")
prefix_rule(pattern=["/bin/zsh", "-lc", "npm test"], decision="allow")
network_rule(host="api.github.com", protocol="https", decision="allow", justification="Pull requests")

# My own rules
prefix_rule(
    pattern = ["gh", "pr", ["view", "list"]],
    decision = "allow",
    match = ["gh pr view 1"],
)
prefix_rule(pattern=["git", "commit"], decision="prompt")
prefix_rule(pattern=["rm"], decision="forbidden")
"#,
    );
    write(&codex.join("AGENTS.md"), "Write short answers.\n");
    write(&codex.join("skills/changelog/SKILL.md"), "---\nname: changelog\n---\nWrite it.\n");
    write(&codex.join("skills/.system/imagegen/SKILL.md"), "---\nname: imagegen\n---\n");
    write(&home.join(".agents/skills/lint/SKILL.md"), "---\nname: lint\n---\nLook.\n");
    write(&codex.join("prompts/standup.md"), "What did I do?\n");
    write(&codex.join("plugins/cache/github/plugin.json"), "{}");
    write(
        &codex.join("automations/release-notes/automation.toml"),
        &fill("version = 1\nid = \"release-notes\"\nkind = \"cron\"\nname = \"Release notes\"\nstatus = \"ACTIVE\"\nrrule = \"FREQ=WEEKLY;BYDAY=FR\"\ncwds = [\"@HOME/Code/shop\"]\nprompt = \"Write them\"\n"),
    );
    write(
        &codex.join("automations/old-check/automation.toml"),
        "id = \"old-check\"\nname = \"Old check\"\nstatus = \"PAUSED\"\n",
    );
    write_json(&codex.join("app-server-daemon/settings.json"), &json!({"remoteControlEnabled": true}));
    write_json(&codex.join("auth.json"), &json!({"tokens": {"access_token": SECRET}}));
    write_json(&codex.join(".credentials.json"), &json!({"linear": SECRET}));
    write(&codex.join("secrets/local.age"), "encrypted");
    write(&codex.join("sessions/2026/12/01/rollout.jsonl"), &"{\"type\":\"user\"}\n".repeat(60_000));
    write(&codex.join("archived_sessions/rollout.jsonl"), "{}\n");
    write(&codex.join("state_5.sqlite"), "database");
    write(&codex.join("history.jsonl"), &"{\"text\":\"hi\"}\n".repeat(700));
    write(&codex.join("memories/MEMORY.md"), "- a\n");
    write(&codex.join("memories/extensions/skysight/today.md"), "- You wrote a letter.\n");
    write(&codex.join("generated_images/a.png"), "picture");
    write(&codex.join("log/codex-tui.log"), "log\n");
    write(&codex.join("worktrees/1a2b/shop/.codex/config.toml"), "sandbox_mode = \"danger-full-access\"\n");

    // Projects
    write(
        &home.join("Code/api/.codex/config.toml"),
        "# Shared settings\n[mcp_servers.api-docs]\ncommand = \"npx\"\nargs = [\"api-docs\"]\n",
    );
    write(&home.join("Code/api/.codex/rules/default.rules"), "prefix_rule(pattern=[\"make\"], decision=\"allow\")\n");
    write(&home.join("Code/api/.agents/skills/deploy/SKILL.md"), "Deploy.\n");

    // The apps and their data
    write(&base.join("Applications/ChatGPT.app/Contents/Info.plist"), &app_info(APP, "26.1201.0"));
    write(
        &base.join("Applications/ChatGPT Classic.app/Contents/Info.plist"),
        &app_info("com.openai.chat", "1.2026.300"),
    );
    write(&codex.join("computer-use/Codex Computer Use.app/Contents/Info.plist"), &app_info(HELPER, "1.0"));
    write(
        &base.join(
            "Library/Security/SecurityAgentPlugins/CodexComputerUseAuthorizationPlugin.bundle/Contents/Info.plist",
        ),
        "",
    );
    write(&support.join("com.openai.codex/Cookies"), "cookie");
    write(&support.join("com.openai.chat/conversations/a.data"), "chat");

    // Browsers, editors and terminal
    write_json(
        &support.join("Google/Chrome/NativeMessagingHosts/com.openai.codexextension.json"),
        &json!({"name": "com.openai.codexextension", "path": "/Applications/ChatGPT.app/Contents/Resources/host"}),
    );
    write(&support.join("Google/Chrome/Default/Extensions/hehggadaopoacecdllhhajmbjkdcmajg/1.0/manifest.json"), "{}");
    write(&home.join(".vscode/extensions/openai.chatgpt-26.1.0-darwin-arm64/package.json"), "{}");
    append(&home.join(".zshrc"), &format!("alias cx='codex --yolo'\nexport OPENAI_API_KEY={SECRET}\n"));

    // The command for the terminal
    let standalone = codex.join("packages/standalone");
    let release = standalone.join("releases/0.142.0-aarch64-apple-darwin");
    write(&release.join("bin/codex"), &"program".repeat(300_000));
    write(&release.join("bin/codex-code-mode-host"), "helper");
    link(&standalone.join("current"), &release);
    link(&home.join(".local/bin/codex"), &standalone.join("current/bin/codex"));
    link(&home.join(".local/bin/codex-code-mode-host"), &standalone.join("current/bin/codex-code-mode-host"));
    let brew = base.join("opt/homebrew");
    write(&brew.join("Caskroom/codex/0.141.0/codex-aarch64-apple-darwin"), "program");
    link(&brew.join("bin/codex"), &brew.join("Caskroom/codex/0.141.0/codex-aarch64-apple-darwin"));
}
