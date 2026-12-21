//! Reads and changes TOML. A change keeps the comments, the order and the
//! format of all other lines. The rest of the app uses JSON values for the data.

use crate::textfile::{self, ReadError};
use serde_json::{Map, Value as Json};
use std::path::Path;
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

/// Reads a TOML file for a scan. `Ok(None)` means that the file does not exist.
pub fn read(path: &Path) -> Result<Option<Json>, ReadError> {
    textfile::read(path)?.map(|text| parse(&text).map(|d| item_json(d.as_item()))).transpose()
}

pub fn parse(text: &str) -> Result<DocumentMut, ReadError> {
    text.parse().map_err(|e: toml_edit::TomlError| {
        ReadError::Damaged(format!("The file is not correct TOML: {}.", e.message()))
    })
}

fn value_json(v: &Value) -> Json {
    match v {
        Value::String(s) => s.value().as_str().into(),
        Value::Integer(n) => (*n.value()).into(),
        Value::Float(n) => (*n.value()).into(),
        Value::Boolean(b) => (*b.value()).into(),
        Value::Datetime(d) => d.value().to_string().into(),
        Value::Array(a) => a.iter().map(value_json).collect(),
        Value::InlineTable(t) => table_json(t),
    }
}

fn table_json(t: &dyn TableLike) -> Json {
    t.iter().map(|(k, v)| (k.to_string(), item_json(v))).collect::<Map<_, _>>().into()
}

pub fn item_json(item: &Item) -> Json {
    match item {
        Item::None => Json::Null,
        Item::Value(v) => value_json(v),
        Item::Table(t) => table_json(t),
        Item::ArrayOfTables(a) => a.iter().map(|t| table_json(t)).collect(),
    }
}

fn json_value(v: &Json) -> Value {
    match v {
        Json::Null => "".into(),
        Json::Bool(b) => (*b).into(),
        Json::Number(n) => match n.as_i64() {
            Some(n) => n.into(),
            None => n.as_f64().unwrap_or_default().into(),
        },
        Json::String(s) => s.as_str().into(),
        Json::Array(a) => Value::Array(a.iter().map(json_value).collect::<Array>()),
        Json::Object(m) => {
            Value::InlineTable(m.iter().map(|(k, v)| (k.as_str(), json_value(v))).collect::<InlineTable>())
        }
    }
}

fn json_table(m: &Map<String, Json>) -> Table {
    m.iter().map(|(k, v)| (k.as_str(), json_item(v))).collect()
}

fn json_item(v: &Json) -> Item {
    match v {
        Json::Object(m) => Item::Table(json_table(m)),
        Json::Array(a) if !a.is_empty() && a.iter().all(Json::is_object) => {
            Item::ArrayOfTables(a.iter().filter_map(Json::as_object).map(json_table).collect::<ArrayOfTables>())
        }
        v => Item::Value(json_value(v)),
    }
}

fn table<'a>(doc: &'a mut DocumentMut, path: &[String]) -> Option<&'a mut dyn TableLike> {
    path.iter().try_fold(doc.as_item_mut(), |item, key| item.as_table_like_mut()?.get_mut(key))?.as_table_like_mut()
}

/// Gives the table, and makes it if it does not exist.
fn table_or_new<'a>(doc: &'a mut DocumentMut, path: &[String]) -> Option<&'a mut dyn TableLike> {
    path.iter()
        .try_fold(doc.as_item_mut(), |item, key| {
            let parent = item.as_table_like_mut()?;
            if !parent.contains_key(key) {
                let mut new = Table::new();
                // Without values of its own, the table needs no header line.
                new.set_implicit(true);
                parent.insert(key, Item::Table(new));
            }
            parent.get_mut(key)
        })?
        .as_table_like_mut()
}

pub fn get(doc: &DocumentMut, path: &[String]) -> Option<Json> {
    path.iter().try_fold(doc.as_item(), |item, key| item.as_table_like()?.get(key)).map(item_json)
}

/// Removes a key and gives its position and value.
pub fn remove_key(doc: &mut DocumentMut, path: &[String]) -> Option<(usize, Json)> {
    let (key, parent) = path.split_last()?;
    let table = table(doc, parent)?;
    let index = table.iter().position(|(k, _)| k == key)?;
    table.remove(key).map(|item| (index, item_json(&item)))
}

/// Sets a value and gives the old value.
pub fn set(doc: &mut DocumentMut, path: &[String], value: &Json) -> Option<Option<Json>> {
    let (key, parent) = path.split_last()?;
    let table = table(doc, parent)?;
    let old = table.get(key).map(item_json);
    let mut new = json_item(value);
    if let (Some(Item::Value(old)), Item::Value(new)) = (table.get(key), &mut new) {
        // A comment after the value stays.
        *new.decor_mut() = old.decor().clone();
    }
    match table.get_mut(key) {
        Some(item) => *item = new,
        None => {
            table.insert(key, new);
        }
    }
    Some(old)
}

/// Puts a key back. Does nothing if the key is there already.
pub fn insert_key(doc: &mut DocumentMut, path: &[String], value: &Json) -> bool {
    let Some((key, parent)) = path.split_last() else { return false };
    match table_or_new(doc, parent) {
        Some(t) if !t.contains_key(key) => {
            t.insert(key, json_item(value));
            true
        }
        _ => false,
    }
}

/// Removes an item from a list and gives its position.
pub fn remove_item(doc: &mut DocumentMut, path: &[String], value: &Json) -> Option<usize> {
    let (key, parent) = path.split_last()?;
    match table(doc, parent)?.get_mut(key)? {
        Item::Value(Value::Array(list)) => {
            let index = list.iter().position(|v| value_json(v) == *value)?;
            list.remove(index);
            Some(index)
        }
        Item::ArrayOfTables(list) => {
            let index = list.iter().position(|t| table_json(t) == *value)?;
            list.remove(index);
            Some(index)
        }
        _ => None,
    }
}

/// Puts an item back in a list. Does nothing if the item is there already.
pub fn insert_item(doc: &mut DocumentMut, path: &[String], index: usize, value: &Json) -> bool {
    let Some((key, parent)) = path.split_last() else { return false };
    let Some(table) = table_or_new(doc, parent) else { return false };
    if !table.contains_key(key) {
        table.insert(key, json_item(&Json::Array(vec![value.clone()])));
        return true;
    }
    match (table.get_mut(key), value.as_object()) {
        (Some(Item::Value(Value::Array(list))), _) if !list.iter().any(|v| value_json(v) == *value) => {
            list.insert(index.min(list.len()), json_value(value));
            true
        }
        (Some(Item::ArrayOfTables(list)), Some(new)) if !list.iter().any(|t| table_json(t) == *value) => {
            list.push(json_table(new));
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jsonfile::path;
    use serde_json::json;

    const TEXT: &str = r#"# My settings
model = "gpt"   # the usual one
approval_policy = "never"

[sandbox_workspace_write]
writable_roots = [
  "/a", # first
  "/b",
]

[projects."/Users/a/my.app"]
trust_level = "trusted"

[mcp_servers.docs]
command = "npx"
args = ["-y", "docs"]

[mcp_servers.docs.env]
TOKEN = "x"

[[hooks.Stop]]
matcher = "a"

[[hooks.Stop]]
matcher = "b"
"#;

    #[test]
    fn a_removal_keeps_all_other_lines() {
        let mut d = parse(TEXT).unwrap();
        assert_eq!(remove_key(&mut d, &path(&["approval_policy"])), Some((1, json!("never"))));
        let (_, server) = remove_key(&mut d, &path(&["mcp_servers", "docs"])).unwrap();
        assert_eq!(server, json!({"command": "npx", "args": ["-y", "docs"], "env": {"TOKEN": "x"}}));
        assert!(remove_key(&mut d, &path(&["projects", "/Users/a/my.app"])).is_some());
        assert_eq!(remove_item(&mut d, &path(&["hooks", "Stop"]), &json!({"matcher": "a"})), Some(0));
        let text = d.to_string();
        for part in ["# My settings", "# the usual one", "# first", "matcher = \"b\""] {
            assert!(text.contains(part), "{part} in {text}");
        }
        for part in ["never", "mcp_servers", "TOKEN", "my.app", "matcher = \"a\""] {
            assert!(!text.contains(part), "{part} in {text}");
        }
        assert!(parse(&text).is_ok());
    }

    #[test]
    fn removed_entries_come_back_with_the_same_meaning() {
        let before = item_json(parse(TEXT).unwrap().as_item());
        let mut d = parse(TEXT).unwrap();
        let mut undo = Vec::new();
        for p in [path(&["mcp_servers", "docs"]), path(&["projects", "/Users/a/my.app"]), path(&["approval_policy"])] {
            let (_, v) = remove_key(&mut d, &p).unwrap();
            undo.push((p, v));
        }
        let stop = path(&["hooks", "Stop"]);
        for m in ["a", "b"] {
            remove_item(&mut d, &stop, &json!({"matcher": m})).unwrap();
        }
        let roots = path(&["sandbox_workspace_write", "writable_roots"]);
        let at = remove_item(&mut d, &roots, &json!("/a")).unwrap();
        // The app writes the file, and later it reads the file again.
        let mut d = parse(&d.to_string()).unwrap();
        for (p, v) in &undo {
            assert!(insert_key(&mut d, p, v));
            assert!(!insert_key(&mut d, p, v), "a key must not come back two times");
        }
        assert!(insert_item(&mut d, &roots, at, &json!("/a")));
        for m in ["a", "b"] {
            assert!(insert_item(&mut d, &stop, 0, &json!({"matcher": m})));
        }
        assert_eq!(item_json(parse(&d.to_string()).unwrap().as_item()), before);
    }

    #[test]
    fn a_new_value_keeps_the_comment() {
        let mut d = parse(TEXT).unwrap();
        assert_eq!(set(&mut d, &path(&["model"]), &json!("other")), Some(Some(json!("gpt"))));
        assert!(d.to_string().contains("model = \"other\"   # the usual one"), "{d}");
        assert_eq!(set(&mut d, &path(&["approvals_reviewer"]), &json!("user")), Some(None));
        assert_eq!(get(&d, &path(&["approvals_reviewer"])), Some(json!("user")));
        assert!(parse(&d.to_string()).is_ok());
    }
}
