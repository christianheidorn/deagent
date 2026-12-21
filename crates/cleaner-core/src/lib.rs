//! Finds the access that AI assistants (Claude, ChatGPT and Codex) have on a
//! Mac, and resets it.
//!
//! `Session` is the only entry point that a user interface needs.

pub mod about;
mod backup;
mod document;
pub mod env;
mod execrules;
mod jsonfile;
pub mod model;
mod reset;
mod rules;
mod scan;
mod secrets;
mod session;
pub mod settings;
mod textfile;
mod tomlfile;

pub use backup::BackupInfo;
pub use reset::{Outcome, StepResult};
pub use scan::Running;
pub use session::Session;
