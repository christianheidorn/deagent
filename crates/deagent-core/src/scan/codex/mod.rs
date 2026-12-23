//! Finds the access of Codex. The ChatGPT app, the `codex` command and the
//! editor add-on use the same folder (`~/.codex`) and the same settings.
//! Reference: https://learn.chatgpt.com/docs/config-file/config-reference

mod config;
mod data;
mod rules;

pub use data::{locked_use_plugin, scan as scan_data};

use super::layer::{Layer, Owner};
use super::{list, Found};
use crate::env::Env;
use crate::model::*;
use base64::Engine;
use serde_json::Value;
use std::path::{Path, PathBuf};

const WIDE: &str = "All projects";
const ORGANIZATION: &str = "Your organization";

fn layer<'a>(env: &'a Env, file: &'a Path, owner: Owner, scope: &'a str, base: &'a Path) -> Layer<'a> {
    Layer { app: App::ChatGpt, env, file, owner, scope, base }
}

/// Reads the settings for all projects. Gives the project folders that Codex
/// knows.
pub fn scan(env: &Env, found: &mut Found) -> Vec<PathBuf> {
    let home = &env.codex_home;
    let mut known = Vec::new();
    let file = home.join("config.toml");
    if let Some(v) = found.toml(env, &file) {
        config::explain(&layer(env, &file, Owner::User, WIDE, home), &v, found);
        known =
            v.get("projects").and_then(Value::as_object).into_iter().flatten().map(|(p, _)| PathBuf::from(p)).collect();
    }
    for name in list(home) {
        if let Some(profile) = name.strip_suffix(".config.toml") {
            let file = home.join(&name);
            if let Some(v) = found.toml(env, &file) {
                config::explain(&layer(env, &file, Owner::User, &format!("Profile {profile}"), home), &v, found);
            }
        }
    }
    hooks_file(env, &home.join("hooks.json"), Owner::User, WIDE, found);
    rules::scan(env, &home.join("rules"), Owner::User, WIDE, found);
    managed(env, found);
    known
}

/// The files and profiles from an administrator.
fn managed(env: &Env, found: &mut Found) {
    let etc = env.root.join("etc/codex");
    for file in [etc.join("config.toml"), etc.join("managed_config.toml"), env.codex_home.join("managed_config.toml")] {
        if let Some(v) = found.toml(env, &file) {
            config::explain(&layer(env, &file, Owner::Managed, ORGANIZATION, &env.home), &v, found);
        }
    }
    rules::scan(env, &etc.join("rules"), Owner::Managed, ORGANIZATION, found);
    let file = etc.join("requirements.toml");
    if let Some(v) = found.toml(env, &file) {
        config::requirements(&layer(env, &file, Owner::Managed, ORGANIZATION, &env.home), &v, found);
    }
    let preferences = env.root.join("Library/Managed Preferences");
    for file in [preferences.join("com.openai.codex.plist"), preferences.join(&env.user).join("com.openai.codex.plist")]
    {
        let Ok(profile) = plist::from_file::<_, Value>(&file) else { continue };
        let read = |key: &str| {
            let data = base64::engine::general_purpose::STANDARD.decode(profile.get(key)?.as_str()?.trim()).ok()?;
            crate::tomlfile::parse(&String::from_utf8(data).ok()?).ok().map(|d| crate::tomlfile::item_json(d.as_item()))
        };
        let l = layer(env, &file, Owner::Managed, ORGANIZATION, &env.home);
        if let Some(v) = read("config_toml_base64") {
            config::explain(&l, &v, found);
        }
        if let Some(v) = read("requirements_toml_base64") {
            config::requirements(&l, &v, found);
        }
    }
}

fn hooks_file(env: &Env, file: &Path, owner: Owner, scope: &str, found: &mut Found) {
    if let Some(v) = found.json(env, file) {
        layer(env, file, owner, scope, &env.home).hooks(v.get("hooks"), found);
    }
}

/// Reads the `.codex` folder of a project.
pub fn scan_project(env: &Env, dir: &Path, scope: &str, found: &mut Found) {
    let codex = dir.join(".codex");
    let file = codex.join("config.toml");
    if let Some(v) = found.toml(env, &file) {
        config::explain(&layer(env, &file, Owner::Shared, scope, &codex), &v, found);
    }
    hooks_file(env, &codex.join("hooks.json"), Owner::Shared, scope, found);
    rules::scan(env, &codex.join("rules"), Owner::Shared, scope, found);
}
