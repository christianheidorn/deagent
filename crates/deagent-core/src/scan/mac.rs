//! Reads the macOS privacy permissions (the TCC databases).

use super::{programs, Found};
use crate::env::Env;
use crate::model::*;
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};

/// Terminals and editors. Claude Code and Codex get the permissions of the app
/// that starts them.
const HOSTS: &[(&str, &str)] = &[
    ("com.apple.Terminal", "Terminal"),
    ("com.googlecode.iterm2", "iTerm"),
    ("com.mitchellh.ghostty", "Ghostty"),
    ("dev.warp.Warp-Stable", "Warp"),
    ("net.kovidgoyal.kitty", "kitty"),
    ("org.alacritty", "Alacritty"),
    ("com.github.wez.wezterm", "WezTerm"),
    ("co.zeit.hyper", "Hyper"),
    ("com.microsoft.VSCode", "Visual Studio Code"),
    ("com.todesktop.230313mzl4w4u92", "Cursor"),
    ("com.exafunction.windsurf", "Windsurf"),
    ("dev.zed.Zed", "Zed"),
];

struct Service {
    name: &'static str,
    label: &'static str,
    summary: &'static str,
    access: &'static [Access],
    reach: Reach,
    risk: Risk,
    /// The page in System Settings > Privacy & Security.
    pane: &'static str,
}

const fn service(
    name: &'static str,
    label: &'static str,
    summary: &'static str,
    access: &'static [Access],
    reach: Reach,
    risk: Risk,
    pane: &'static str,
) -> Service {
    Service { name, label, summary, access, reach, risk, pane }
}

use Access::*;
const FILES: &[Access] = &[ReadFiles, ChangeFiles];
const SERVICES: &[Service] = &[
    service(
        "SystemPolicyAllFiles",
        "Full Disk Access",
        "can read and change almost all files on this Mac, also the data of other apps.",
        FILES,
        Reach::Mac,
        Risk::High,
        "Privacy_AllFiles",
    ),
    service(
        "Accessibility",
        "Accessibility",
        "can click, type and control all apps.",
        &[ControlMac],
        Reach::Mac,
        Risk::High,
        "Privacy_Accessibility",
    ),
    service(
        "PostEvent",
        "Send keys and clicks",
        "can send keys and clicks to all apps.",
        &[ControlMac],
        Reach::Mac,
        Risk::High,
        "Privacy_Accessibility",
    ),
    service(
        "ListenEvent",
        "Input Monitoring",
        "can see all keys that you press.",
        &[ControlMac],
        Reach::Mac,
        Risk::High,
        "Privacy_ListenEvent",
    ),
    service(
        "ScreenCapture",
        "Screen Recording",
        "can see your screen.",
        &[SeeScreen],
        Reach::Mac,
        Risk::High,
        "Privacy_ScreenCapture",
    ),
    service(
        "AudioCapture",
        "System Audio Recording",
        "can record the sound of this Mac.",
        &[Listen],
        Reach::Mac,
        Risk::High,
        "Privacy_AudioCapture",
    ),
    service(
        "SystemPolicyAppBundles",
        "App Management",
        "can change other apps.",
        &[ChangeFiles],
        Reach::Mac,
        Risk::High,
        "Privacy_AppBundles",
    ),
    service(
        "SystemPolicyAppData",
        "Data of other apps",
        "can read and change the data of other apps.",
        FILES,
        Reach::Account,
        Risk::High,
        "Privacy_AllFiles",
    ),
    service(
        "SystemPolicySysAdminFiles",
        "System administration files",
        "can change files for system administration.",
        FILES,
        Reach::Mac,
        Risk::High,
        "Privacy_AllFiles",
    ),
    service(
        "AppleEvents",
        "Automation",
        "can control another app.",
        &[ControlMac],
        Reach::Item,
        Risk::Medium,
        "Privacy_Automation",
    ),
    service(
        "DeveloperTool",
        "Developer Tools",
        "can run software that macOS did not examine.",
        &[RunCommands],
        Reach::Mac,
        Risk::Medium,
        "Privacy_DevTools",
    ),
    service(
        "SystemPolicyDocumentsFolder",
        "Documents folder",
        "can use the files in your Documents folder.",
        FILES,
        Reach::Account,
        Risk::Medium,
        "Privacy_FilesAndFolders",
    ),
    service(
        "SystemPolicyDesktopFolder",
        "Desktop folder",
        "can use the files on your Desktop.",
        FILES,
        Reach::Account,
        Risk::Medium,
        "Privacy_FilesAndFolders",
    ),
    service(
        "SystemPolicyDownloadsFolder",
        "Downloads folder",
        "can use the files in your Downloads folder.",
        FILES,
        Reach::Account,
        Risk::Medium,
        "Privacy_FilesAndFolders",
    ),
    service(
        "SystemPolicyNetworkVolumes",
        "Network disks",
        "can use the files on network disks.",
        FILES,
        Reach::Mac,
        Risk::Medium,
        "Privacy_FilesAndFolders",
    ),
    service(
        "SystemPolicyRemovableVolumes",
        "External disks",
        "can use the files on external disks.",
        FILES,
        Reach::Mac,
        Risk::Medium,
        "Privacy_FilesAndFolders",
    ),
    service(
        "FileProviderDomain",
        "Cloud storage files",
        "can use files in a cloud storage app.",
        FILES,
        Reach::Account,
        Risk::Medium,
        "Privacy_FilesAndFolders",
    ),
    service("Ubiquity", "iCloud", "can keep data in iCloud.", &[UseAccounts], Reach::Item, Risk::Low, "Privacy"),
    service(
        "Microphone",
        "Microphone",
        "can use the microphone.",
        &[Listen],
        Reach::Mac,
        Risk::Medium,
        "Privacy_Microphone",
    ),
    service("Camera", "Camera", "can use the camera.", &[Listen], Reach::Mac, Risk::Medium, "Privacy_Camera"),
    service(
        "SpeechRecognition",
        "Speech Recognition",
        "can send speech to Apple for recognition.",
        &[Listen],
        Reach::Item,
        Risk::Low,
        "Privacy_SpeechRecognition",
    ),
    service(
        "Photos",
        "Photos",
        "can use your photo library.",
        &[PersonalData],
        Reach::Account,
        Risk::Medium,
        "Privacy_Photos",
    ),
    service(
        "PhotosAdd",
        "Add photos",
        "can add photos to your library.",
        &[PersonalData],
        Reach::Item,
        Risk::Low,
        "Privacy_Photos",
    ),
    service(
        "AddressBook",
        "Contacts",
        "can use your contacts.",
        &[PersonalData],
        Reach::Account,
        Risk::Medium,
        "Privacy_Contacts",
    ),
    service(
        "Calendar",
        "Calendars",
        "can use your calendars.",
        &[PersonalData],
        Reach::Account,
        Risk::Medium,
        "Privacy_Calendars",
    ),
    service(
        "Reminders",
        "Reminders",
        "can use your reminders.",
        &[PersonalData],
        Reach::Account,
        Risk::Medium,
        "Privacy_Reminders",
    ),
    service(
        "MediaLibrary",
        "Media and Apple Music",
        "can use your media library.",
        &[PersonalData],
        Reach::Account,
        Risk::Low,
        "Privacy_Media",
    ),
    service(
        "BluetoothAlways",
        "Bluetooth",
        "can use Bluetooth devices.",
        &[ControlMac],
        Reach::Item,
        Risk::Low,
        "Privacy_Bluetooth",
    ),
];

fn user_db(env: &Env) -> PathBuf {
    env.app_support().join("com.apple.TCC/TCC.db")
}

fn system_db(env: &Env) -> PathBuf {
    env.root.join("Library/Application Support/com.apple.TCC/TCC.db")
}

/// macOS lets only apps with Full Disk Access open this file.
pub fn has_full_disk_access(env: &Env) -> bool {
    std::fs::File::open(user_db(env)).is_ok()
}

fn pane_url(pane: &str) -> String {
    format!("x-apple.systempreferences:com.apple.preference.security?{pane}")
}

struct Row {
    service: String,
    client: String,
    is_path: bool,
    auth: i64,
    target: Option<String>,
}

fn read(db: &Path) -> rusqlite::Result<Vec<Row>> {
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut q =
        conn.prepare("SELECT service, client, client_type, auth_value, indirect_object_identifier FROM access")?;
    let rows = q.query_map([], |r| {
        Ok(Row {
            service: r.get(0)?,
            client: r.get(1)?,
            is_path: r.get::<_, i64>(2)? == 1,
            auth: r.get(3)?,
            target: r.get::<_, Option<String>>(4)?.filter(|t| t != "UNUSED"),
        })
    })?;
    rows.collect()
}

pub fn scan(env: &Env, found: &mut Found) {
    let present = super::present(env);
    let mut readable = false;
    for (db, key) in [(user_db(env), "Your account"), (system_db(env), "This Mac")] {
        match read(&db) {
            Ok(rows) => {
                readable = true;
                for row in rows {
                    if let Some(f) = explain(&row, &present) {
                        found.add(f.scope(key).source(env.source(&db, Some("access"))));
                    }
                }
            }
            Err(e) if has_full_disk_access(env) && db.exists() => {
                found.gap(env.show(&db), format!("The database is not readable: {e}."), false);
            }
            Err(_) => {}
        }
    }
    if !readable {
        found.gap("macOS permissions", "macOS shows its permission list only to apps with Full Disk Access.", true);
        for a in programs::desktop_apps(env) {
            let Some((group, name)) = programs::names(&a.bundle_id) else { continue };
            found.add(
                Finding::grant(Area::Mac, group, "Permissions that are not visible")
                    .apps(&[a.app])
                    .summary(format!(
                        "{name} can have macOS permissions. This app cannot see them without Full Disk Access."
                    ))
                    .access(&[ReadFiles, ControlMac, SeeScreen, Listen])
                    .reach(Reach::Mac)
                    .risk(Risk::Medium)
                    .scope("This Mac")
                    .auto(
                        Preset::Access,
                        vec![Action::ResetMacPermission { service: "All".into(), bundle_id: a.bundle_id }],
                        format!("macOS removes all permissions of this app. {name} asks you again."),
                    ),
            );
        }
    }
}

fn is_claude(client: &str) -> bool {
    let c = client.to_lowercase();
    c.contains("com.anthropic.")
        || c.ends_with("/claude")
        || c.contains("/claude/versions/")
        || c.contains("/claude.app/")
        || c.contains("claude-code")
}

fn is_chatgpt(client: &str) -> bool {
    let c = client.to_lowercase();
    c.contains("com.openai.")
        || c.ends_with("/codex")
        || c.contains("/@openai/codex")
        || c.contains("/chatgpt.app/")
        || c.contains("/codex.app/")
}

/// The group and the name of a program of an assistant.
fn program(row: &Row, app: App) -> (&'static str, String) {
    match programs::names(&row.client) {
        Some((group, name)) => (group, name.into()),
        None if row.is_path => (app.coder(), app.coder().into()),
        None => (app.coder(), row.client.clone()),
    }
}

/// `present` has the assistants that a terminal can start.
fn explain(row: &Row, present: &[App]) -> Option<Finding> {
    let app = if is_claude(&row.client) {
        Some(App::Claude)
    } else if is_chatgpt(&row.client) {
        Some(App::ChatGpt)
    } else {
        None
    };
    let host = HOSTS.iter().find(|(id, _)| *id == row.client).map(|(_, n)| *n);
    if app.is_none() && (host.is_none() || present.is_empty()) {
        return None;
    }
    let short = row.service.strip_prefix("kTCCService").unwrap_or(&row.service);
    let known = SERVICES.iter().find(|s| s.name == short);
    let label = known.map_or(short, |s| s.label);
    let what = known.map_or("has this macOS permission.", |s| s.summary);
    let (group, who) = match (app, host) {
        (Some(app), _) => program(row, app),
        (None, name) => ("Through your terminal or editor", name.unwrap_or("").to_string()),
    };
    let one = app.map(|a| [a]);
    let apps = one.as_ref().map_or(present, |a| &a[..]);
    let title = match (&row.target, host) {
        (Some(t), _) => format!("{label}: {t}"),
        (None, Some(name)) => format!("{label} of {name}"),
        _ => label.to_string(),
    };

    if row.auth == 0 {
        // A refusal for a terminal is not about an assistant.
        return app.map(|_| {
            Finding::protection(Area::Mac, "Limits", format!("No access: {title}"))
                .apps(apps)
                .summary("You refused this permission.")
                .access(known.map_or(&[], |s| s.access))
                .detail("App", row.client.clone())
        });
    }
    if row.auth == 1 {
        return None;
    }
    let f = Finding::grant(Area::Mac, group, title)
        .apps(apps)
        .access(known.map_or(&[ControlMac], |s| s.access))
        .reach(known.map_or(Reach::Item, |s| s.reach))
        .risk(known.map_or(Risk::Medium, |s| s.risk))
        .detail("App", row.client.clone())
        .detail("Extent", if row.auth == 3 { "Limited" } else { "" });
    let link = Some(("Open System Settings", pane_url(known.map_or("Privacy", |s| s.pane))));
    Some(if host.is_some() {
        let same = match present {
            [one] => format!("{} gets the same access when you start it there.", one.coder()),
            _ => format!(
                "{} get the same access when you start them there.",
                present.iter().map(|a| a.coder()).collect::<Vec<_>>().join(" and ")
            ),
        };
        f.summary(format!("{who} {what} {same}")).manual(
            format!("This permission belongs to {who}. Turn it off in System Settings if you do not need it."),
            link,
        )
    } else if row.is_path {
        f.summary(format!("{who} {what}"))
            .manual("macOS cannot reset a command line tool. Turn it off in System Settings.", link)
    } else {
        f.summary(format!("{who} {what}")).auto(
            Preset::Access,
            vec![Action::ResetMacPermission { service: short.to_string(), bundle_id: row.client.clone() }],
            "macOS removes this permission. The app asks you again.",
        )
    })
}
