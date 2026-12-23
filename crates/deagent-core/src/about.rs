//! The facts about this app. They come from `[workspace.package]` in the main
//! `Cargo.toml`, so that you change them in only one place.

use serde::Serialize;

#[derive(Serialize, Debug, Clone, Copy)]
pub struct About {
    pub version: &'static str,
    pub developer: &'static str,
    pub license: &'static str,
    /// The address of the source code, when it is online.
    pub source: Option<&'static str>,
    /// The website of this app.
    pub website: Option<&'static str>,
}

const fn address(text: &'static str) -> Option<&'static str> {
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

pub const ABOUT: About = About {
    version: env!("CARGO_PKG_VERSION"),
    developer: env!("CARGO_PKG_AUTHORS"),
    license: env!("CARGO_PKG_LICENSE"),
    source: address(env!("CARGO_PKG_REPOSITORY")),
    website: address(env!("CARGO_PKG_HOMEPAGE")),
};

impl About {
    /// The address of a page. The window can open only these pages.
    pub fn page(&self, name: &str) -> Option<&'static str> {
        match name {
            "source" => self.source,
            "releases" => self.source.and(address(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"))),
            "issues" => self.source.and(address(concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new/choose"))),
            "website" => self.website,
            _ => None,
        }
        .filter(|a| a.starts_with("https://"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_own_pages_open() {
        let about = About { source: Some("https://example.com/code"), website: Some("file:///etc/passwd"), ..ABOUT };
        assert_eq!(about.page("source"), Some("https://example.com/code"));
        assert_eq!(about.page("website"), None);
        assert_eq!(about.page("https://example.com"), None);
        assert_eq!(About { source: None, ..ABOUT }.page("releases"), None);
        assert!(!ABOUT.developer.is_empty() && !ABOUT.license.is_empty());
    }
}
