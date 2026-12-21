//! A settings file that the app can change. The file type decides how: JSON for
//! Claude, TOML and rules for Codex.

use crate::backup::Undo;
use crate::model::Action;
use crate::textfile::{self, ReadError};
use crate::{execrules, jsonfile, tomlfile};
use serde_json::Value;
use std::path::Path;
use toml_edit::DocumentMut;

pub struct Document {
    before: String,
    data: Data,
}

enum Data {
    Json(Value),
    Toml(DocumentMut),
    Rules(String),
}

const CHANGED: &str = "This setting has a newer value, so it did not change.";

impl Document {
    /// `Ok(None)` means that the file does not exist.
    pub fn open(file: &Path) -> Result<Option<Document>, ReadError> {
        let Some(before) = textfile::read(file)? else { return Ok(None) };
        let data = match file.extension().and_then(|e| e.to_str()) {
            Some("toml") => Data::Toml(tomlfile::parse(&before)?),
            Some("rules") => Data::Rules(before.clone()),
            _ => Data::Json(jsonfile::parse(&before)?),
        };
        Ok(Some(Document { before, data }))
    }

    pub fn text(&self) -> Result<String, String> {
        match &self.data {
            Data::Json(v) => jsonfile::format_like(&self.before, v).map_err(|e| e.to_string()),
            Data::Toml(d) => Ok(d.to_string()),
            Data::Rules(t) => Ok(t.clone()),
        }
    }

    /// Makes a change. Gives no undo step if the entry is gone already.
    pub fn apply(&mut self, action: &Action) -> Option<Undo> {
        match (&mut self.data, action.clone()) {
            (Data::Json(root), Action::RemoveKey { file, path }) => {
                let (index, value) = jsonfile::remove_key(root, &path)?;
                Some(Undo::InsertKey { file, path, index, value })
            }
            (Data::Toml(root), Action::RemoveKey { file, path }) => {
                let (index, value) = tomlfile::remove_key(root, &path)?;
                Some(Undo::InsertKey { file, path, index, value })
            }
            (Data::Json(root), Action::RemoveItem { file, path, value }) => {
                let index = jsonfile::remove_item(root, &path, &value)?;
                Some(Undo::InsertItem { file, path, index, value })
            }
            (Data::Toml(root), Action::RemoveItem { file, path, value }) => {
                let index = tomlfile::remove_item(root, &path, &value)?;
                Some(Undo::InsertItem { file, path, index, value })
            }
            (Data::Json(root), Action::SetValue { file, path, value }) => {
                let old = jsonfile::set(root, &path, value.clone())?;
                (old.as_ref() != Some(&value)).then_some(Undo::SetValue { file, path, old, new: value })
            }
            (Data::Toml(root), Action::SetValue { file, path, value }) => {
                let old = tomlfile::set(root, &path, &value)?;
                (old.as_ref() != Some(&value)).then_some(Undo::SetValue { file, path, old, new: value })
            }
            (Data::Rules(all), Action::RemoveText { file, text }) => {
                execrules::remove(all, &text).then_some(Undo::InsertText { file, text })
            }
            _ => None,
        }
    }

    /// Brings one entry back. Gives a message if this was not possible.
    pub fn undo(&mut self, undo: &Undo) -> Option<String> {
        let done = match (&mut self.data, undo) {
            (Data::Json(root), Undo::InsertKey { path, index, value, .. }) => {
                jsonfile::insert_key(root, path, *index, value.clone())
            }
            (Data::Toml(root), Undo::InsertKey { path, value, .. }) => tomlfile::insert_key(root, path, value),
            (Data::Json(root), Undo::InsertItem { path, index, value, .. }) => {
                jsonfile::insert_item(root, path, *index, value.clone())
            }
            (Data::Toml(root), Undo::InsertItem { path, index, value, .. }) => {
                tomlfile::insert_item(root, path, *index, value)
            }
            (Data::Json(root), Undo::SetValue { path, old, new, .. }) => {
                jsonfile::get(root, path) == Some(new)
                    && match old {
                        Some(v) => jsonfile::set(root, path, v.clone()).is_some(),
                        None => jsonfile::remove_key(root, path).is_some(),
                    }
            }
            (Data::Toml(root), Undo::SetValue { path, old, new, .. }) => {
                tomlfile::get(root, path).as_ref() == Some(new)
                    && match old {
                        Some(v) => tomlfile::set(root, path, v).is_some(),
                        None => tomlfile::remove_key(root, path).is_some(),
                    }
            }
            (Data::Rules(all), Undo::InsertText { text, .. }) => execrules::append(all, text),
            _ => false,
        };
        (!done).then(|| CHANGED.into())
    }
}
