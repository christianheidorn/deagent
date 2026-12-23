//! Reads and changes JSON. A change keeps the order of the keys and all other
//! values in the file.

use crate::textfile::{self, ReadError};
use serde::Serialize;
use serde_json::{Map, Value};
use std::io;
use std::path::Path;

/// Reads a JSON file for a scan. `Ok(None)` means that the file does not exist.
pub fn read(path: &Path) -> Result<Option<Value>, ReadError> {
    textfile::read(path)?.map(|text| parse(&text)).transpose()
}

pub fn parse(text: &str) -> Result<Value, ReadError> {
    serde_json::from_str(text).map_err(|e| ReadError::Damaged(format!("The file is not correct JSON: {e}.")))
}

pub fn get<'a>(root: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(root, |v, k| v.get(k))
}

fn parent<'a>(root: &'a mut Value, path: &'a [String]) -> Option<(&'a mut Map<String, Value>, &'a String)> {
    let (last, rest) = path.split_last()?;
    let map = rest.iter().try_fold(root, |v, k| v.get_mut(k))?.as_object_mut()?;
    Some((map, last))
}

/// Removes a key and gives its position and value.
pub fn remove_key(root: &mut Value, path: &[String]) -> Option<(usize, Value)> {
    let (map, key) = parent(root, path)?;
    let index = map.keys().position(|k| k == key)?;
    map.shift_remove(key).map(|v| (index, v))
}

/// Sets a value and gives the old value.
pub fn set(root: &mut Value, path: &[String], value: Value) -> Option<Option<Value>> {
    let (map, key) = parent(root, path)?;
    Some(map.insert(key.clone(), value))
}

/// Puts a key back at its old position.
pub fn insert_key(root: &mut Value, path: &[String], index: usize, value: Value) -> bool {
    let Some((map, key)) = parent(root, path) else {
        return false;
    };
    if map.contains_key(key) {
        return false;
    }
    map.shift_insert(index.min(map.len()), key.clone(), value);
    true
}

/// Removes an item from a list and gives its position.
pub fn remove_item(root: &mut Value, path: &[String], item: &Value) -> Option<usize> {
    let list = path.iter().try_fold(root, |v, k| v.get_mut(k))?.as_array_mut()?;
    let index = list.iter().position(|v| v == item)?;
    list.remove(index);
    Some(index)
}

/// Puts an item back in a list. Does nothing if the item is there already.
pub fn insert_item(root: &mut Value, path: &[String], index: usize, item: Value) -> bool {
    let Some(list) = path.iter().try_fold(root, |v, k| v.get_mut(k)).and_then(Value::as_array_mut) else {
        return false;
    };
    if list.contains(&item) {
        return false;
    }
    list.insert(index.min(list.len()), item);
    true
}

/// Makes the text of a file. Uses the same indentation as the old text.
pub fn format_like(before: &str, value: &Value) -> io::Result<String> {
    let trimmed = before.trim_end();
    let mut text = match trimmed.lines().nth(1) {
        None if trimmed.len() > 2 => serde_json::to_string(value)?,
        None => serde_json::to_string_pretty(value)?,
        Some(line) => {
            let indent = &line[..line.len() - line.trim_start().len()];
            let indent = if indent.is_empty() { "  " } else { indent };
            let mut out = Vec::new();
            let format = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
            value.serialize(&mut serde_json::Serializer::with_formatter(&mut out, format))?;
            String::from_utf8(out).map_err(io::Error::other)?
        }
    };
    if before.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

/// Makes a path from string parts.
pub fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_change_keeps_order_and_numbers() {
        let text = "{\n  \"z\": 0.12345678901234567890,\n  \"b\": [\n    \"x\",\n    \"y\"\n  ],\n  \"a\": 1\n}\n";
        let mut v = parse(text).unwrap();
        let p = path(&["b"]);
        let at = remove_item(&mut v, &p, &json!("x")).unwrap();
        assert!(!format_like(text, &v).unwrap().contains("\"x\""));
        assert!(insert_item(&mut v, &p, at, json!("x")));
        let (at, old) = remove_key(&mut v, &p).unwrap();
        assert!(insert_key(&mut v, &p, at, old));
        assert_eq!(format_like(text, &v).unwrap(), text);
    }

    #[test]
    fn the_text_keeps_the_indentation() {
        let v = json!({"a": {"b": 1}});
        let tabs = "{\n\t\"a\": {\n\t\t\"b\": 1\n\t}\n}";
        assert_eq!(format_like(tabs, &v).unwrap(), tabs);
        let small = "{\"a\":{\"b\":1}}";
        assert_eq!(format_like(small, &v).unwrap(), small);
    }
}
