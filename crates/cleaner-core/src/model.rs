//! The data that a scan produces. The user interface shows exactly this data.

use serde::{Serialize, Serializer};
use serde_json::Value;
use std::path::PathBuf;

/// An assistant that can have access to the Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum App {
    Claude,
    /// The ChatGPT apps and Codex. The new ChatGPT app, the Codex command and
    /// the editor add-on use the same settings, so they are one assistant here.
    ChatGpt,
}

impl App {
    /// The name of the assistant.
    pub fn name(self) -> &'static str {
        match self {
            App::Claude => "Claude",
            App::ChatGpt => "ChatGPT",
        }
    }

    /// The name of the part that works on files and commands.
    pub fn coder(self) -> &'static str {
        match self {
            App::Claude => "Claude Code",
            App::ChatGpt => "Codex",
        }
    }
}

/// The part of the Mac that an entry belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Mac,
    Folders,
    Commands,
    Connections,
    Automation,
    Extensions,
    Browsers,
    SignIns,
    History,
    /// Installed programs. They are not access, so no preset includes them.
    Programs,
}

/// What an assistant can do with an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    ReadFiles,
    ChangeFiles,
    RunCommands,
    UseNetwork,
    ControlMac,
    SeeScreen,
    Listen,
    PersonalData,
    UseAccounts,
    KeepData,
}

/// How far the access goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    Item,
    Project,
    Account,
    Mac,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Gives access to an assistant.
    Grant,
    /// Limits an assistant. A reset never removes it.
    Protection,
    /// Gives no access at this time, but is useful to know.
    Note,
}

/// The smallest preset that includes an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// Permissions, trust and connections.
    Access,
    /// Also add-ons, jobs, sign-ins and history.
    CleanSlate,
    /// Only when the user selects the entry.
    Pick,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    RemoveKey {
        file: PathBuf,
        path: Vec<String>,
    },
    RemoveItem {
        file: PathBuf,
        path: Vec<String>,
        value: Value,
    },
    SetValue {
        file: PathBuf,
        path: Vec<String>,
        value: Value,
    },
    /// Removes one statement from a file with Codex rules.
    RemoveText {
        file: PathBuf,
        text: String,
    },
    /// Moves a file or folder into the backup.
    MoveAway {
        path: PathBuf,
    },
    StopAgent {
        label: String,
        plist: PathBuf,
    },
    ResetMacPermission {
        service: String,
        bundle_id: String,
    },
    DeleteKeychainItem {
        service: String,
        account: String,
    },
}

impl Action {
    /// `false` when the backup cannot bring the entry back.
    pub fn can_undo(&self) -> bool {
        !matches!(self, Action::ResetMacPermission { .. } | Action::DeleteKeychainItem { .. })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Link {
    pub label: String,
    /// The user interface gets only the label. It opens a link by finding ID.
    #[serde(skip)]
    pub url: String,
}

#[derive(Clone, Debug)]
pub enum Reset {
    Auto { actions: Vec<Action>, preset: Preset, effect: String },
    Manual { how: String, link: Option<Link> },
    None,
}

impl Serialize for Reset {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(None)?;
        match self {
            Reset::Auto { actions, preset, effect } => {
                m.serialize_entry("mode", "auto")?;
                m.serialize_entry("preset", preset)?;
                m.serialize_entry("effect", effect)?;
                m.serialize_entry("undo", &actions.iter().all(Action::can_undo))?;
            }
            Reset::Manual { how, link } => {
                m.serialize_entry("mode", "manual")?;
                m.serialize_entry("effect", how)?;
                m.serialize_entry("link", link)?;
            }
            Reset::None => m.serialize_entry("mode", "none")?,
        }
        m.end()
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub path: PathBuf,
    /// The path with `~` in place of the home folder.
    pub display: String,
    /// The key in the file, for example `permissions.allow`.
    pub key: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Detail {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    pub id: String,
    /// The assistants that have this access.
    pub apps: Vec<App>,
    pub area: Area,
    pub group: String,
    pub kind: Kind,
    pub title: String,
    pub summary: String,
    pub access: Vec<Access>,
    pub reach: Reach,
    pub risk: Risk,
    /// Where the entry applies, for example `All projects`.
    pub scope: String,
    /// The desktop app of the assistant uses the same setting or file.
    pub shared: bool,
    pub source: Option<Source>,
    pub details: Vec<Detail>,
    pub reset: Reset,
}

impl Finding {
    pub fn grant(area: Area, group: &str, title: impl Into<String>) -> Self {
        Finding {
            id: String::new(),
            apps: vec![App::Claude],
            area,
            group: group.to_string(),
            kind: Kind::Grant,
            title: title.into(),
            summary: String::new(),
            access: Vec::new(),
            reach: Reach::Item,
            risk: Risk::Low,
            scope: "All projects".to_string(),
            shared: false,
            source: None,
            details: Vec::new(),
            reset: Reset::None,
        }
    }

    pub fn protection(area: Area, group: &str, title: impl Into<String>) -> Self {
        Finding { kind: Kind::Protection, ..Finding::grant(area, group, title) }
    }

    pub fn note(area: Area, group: &str, title: impl Into<String>) -> Self {
        Finding { kind: Kind::Note, ..Finding::grant(area, group, title) }
    }

    pub fn apps(mut self, apps: &[App]) -> Self {
        self.apps = apps.to_vec();
        self
    }

    pub fn summary(mut self, s: impl Into<String>) -> Self {
        self.summary = s.into();
        self
    }

    pub fn access(mut self, a: &[Access]) -> Self {
        self.access = a.to_vec();
        self
    }

    pub fn reach(mut self, r: Reach) -> Self {
        self.reach = r;
        self
    }

    pub fn risk(mut self, r: Risk) -> Self {
        self.risk = r;
        self
    }

    pub fn scope(mut self, s: impl Into<String>) -> Self {
        self.scope = s.into();
        self
    }

    pub fn source(mut self, s: Source) -> Self {
        self.source = Some(s);
        self
    }

    pub fn detail(mut self, label: &str, value: impl Into<String>) -> Self {
        let value = value.into();
        if !value.is_empty() {
            self.details.push(Detail { label: label.to_string(), value });
        }
        self
    }

    pub fn auto(mut self, preset: Preset, actions: Vec<Action>, effect: impl Into<String>) -> Self {
        self.reset = Reset::Auto { actions, preset, effect: effect.into() };
        self
    }

    pub fn manual(mut self, how: impl Into<String>, link: Option<(&str, String)>) -> Self {
        self.reset =
            Reset::Manual { how: how.into(), link: link.map(|(label, url)| Link { label: label.to_string(), url }) };
        self
    }

    /// Sets an ID that stays the same between scans.
    pub(crate) fn seal(mut self) -> Self {
        let path = self
            .source
            .as_ref()
            .map(|s| format!("{}#{}", s.path.display(), s.key.as_deref().unwrap_or("")))
            .unwrap_or_default();
        let text = format!("{:?}|{:?}|{}|{}|{}|{}", self.apps, self.area, self.group, self.title, self.scope, path);
        self.id = crate::textfile::fingerprint(&text);
        self
    }
}

/// A place that the scan could not read.
#[derive(Clone, Debug, Serialize)]
pub struct Gap {
    pub title: String,
    pub reason: String,
    /// `true` when Full Disk Access removes this gap.
    pub needs_full_disk_access: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// The assistants that are on this Mac.
    pub apps: Vec<App>,
    pub findings: Vec<Finding>,
    pub gaps: Vec<Gap>,
    pub full_disk_access: bool,
    pub projects_checked: usize,
    pub duration_ms: u64,
    pub scanned_at: String,
}
