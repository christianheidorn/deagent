//! The settings of this app. They are in one small file in the folder of the
//! app. A damaged file never stops the app: it then uses the standard values.

use crate::backup;
use crate::env::Env;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::{fs, io};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// The assistant that the pages show after the start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FirstView {
    #[default]
    All,
    Claude,
    ChatGpt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "or_standard")]
    pub appearance: Appearance,
    /// The start screen stays for its full animation, also after a fast scan.
    #[serde(deserialize_with = "or_true")]
    pub start_animation: bool,
    #[serde(deserialize_with = "or_standard")]
    pub first_view: FirstView,
    /// Shows all pages. Without it, the window shows only the most important things.
    #[serde(deserialize_with = "or_standard")]
    pub advanced: bool,
    /// Looks for projects also on external disks.
    #[serde(deserialize_with = "or_standard")]
    pub external_disks: bool,
    /// Deletes the backups that are older than this number of days.
    #[serde(deserialize_with = "days")]
    pub keep_backups_days: Option<u16>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            appearance: Appearance::System,
            start_animation: true,
            first_view: FirstView::All,
            advanced: false,
            external_disks: false,
            keep_backups_days: None,
        }
    }
}

/// The choices for `keep_backups_days`. With another value, no backup goes away.
const DAYS: [u16; 3] = [30, 90, 365];

/// One value that is not correct must not change the other settings.
fn or_standard<'de, D: Deserializer<'de>, T: Default + serde::de::DeserializeOwned>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
}

fn or_true<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)?.as_bool().unwrap_or(true))
}

fn days<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u16>, D::Error> {
    Ok(or_standard::<D, Option<u16>>(d)?.filter(|n| DAYS.contains(n)))
}

fn file(env: &Env) -> PathBuf {
    env.app_dir().join("settings.json")
}

pub fn load(env: &Env) -> Settings {
    fs::read_to_string(file(env)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Writes the file in one step, so that it is always complete.
pub fn save(env: &Env, settings: &Settings) -> io::Result<()> {
    let to = file(env);
    backup::private_dir(&env.app_dir())?;
    let new = to.with_extension("json.new");
    fs::write(&new, serde_json::to_string_pretty(settings)? + "\n")?;
    fs::rename(new, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::NoRunner;
    use std::sync::Arc;

    #[test]
    fn settings_come_back_after_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let env = Env::sandbox(dir.path(), Arc::new(NoRunner));
        assert_eq!(load(&env), Settings::default());
        let mine = Settings {
            appearance: Appearance::Dark,
            keep_backups_days: Some(90),
            external_disks: true,
            advanced: true,
            ..Settings::default()
        };
        save(&env, &mine).unwrap();
        assert_eq!(load(&env), mine);
    }

    #[test]
    fn a_bad_value_changes_only_itself() {
        let read = |text: &str| serde_json::from_str::<Settings>(text).unwrap();
        let s = read(
            r#"{"appearance":"pink","start_animation":"no","first_view":"chatgpt","advanced":"yes","keep_backups_days":1,"new":true}"#,
        );
        assert_eq!(s, Settings { first_view: FirstView::ChatGpt, ..Settings::default() });
        assert_eq!(read(r#"{"keep_backups_days":-30}"#).keep_backups_days, None);
        assert_eq!(read("{}"), Settings::default());
    }

    #[test]
    fn a_damaged_file_gives_the_standard_values() {
        let dir = tempfile::tempdir().unwrap();
        let env = Env::sandbox(dir.path(), Arc::new(NoRunner));
        save(&env, &Settings::default()).unwrap();
        fs::write(file(&env), "{ not json").unwrap();
        assert_eq!(load(&env), Settings::default());
    }
}
