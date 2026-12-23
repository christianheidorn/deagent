//! Hides secret values. A report shows the name of a key, never its value.

const HIDDEN: &str = "•••";

pub fn is_secret_name(name: &str) -> bool {
    let n = name.to_lowercase().replace('-', "_");
    if ["authorization", "cookie", "credential", "password", "passwd", "secret", "token", "apikey", "bearer"]
        .iter()
        .any(|w| n.contains(w))
    {
        // `MAX_TOKENS` is a limit, not a secret.
        return !n.contains("tokens");
    }
    n.split('_').any(|w| matches!(w, "key" | "pat" | "auth" | "pwd"))
}

fn looks_secret(word: &str) -> bool {
    const STARTS: &[&str] = &["sk-", "ghp_", "gho_", "github_pat_", "xoxb-", "xoxp-", "glpat-", "AKIA", "eyJ"];
    let w = word.trim_matches(|c| c == '"' || c == '\'');
    STARTS.iter().any(|s| w.starts_with(s) && w.len() > 12)
        || (w.len() >= 32
            && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '=')
            && w.chars().any(|c| c.is_ascii_digit())
            && w.chars().any(|c| c.is_ascii_alphabetic()))
}

/// Hides user names, passwords and parameters in a web address.
pub fn clean_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let (rest, has_query) = match rest.find(['?', '#']) {
        Some(at) => (&rest[..at], true),
        None => (rest, false),
    };
    let (host, path) = match rest.find('/') {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    let host = host.rsplit('@').next().unwrap_or(host);
    let path: Vec<&str> = path.split('/').map(|p| if looks_secret(p) { HIDDEN } else { p }).collect();
    format!("{scheme}://{host}{}{}", path.join("/"), if has_query { "?•••" } else { "" })
}

/// Hides secrets in a list of command arguments.
pub fn clean_args<'a>(args: impl IntoIterator<Item = &'a str>) -> String {
    let mut hide_next = false;
    let mut out: Vec<String> = Vec::new();
    for arg in args {
        let hide = std::mem::take(&mut hide_next);
        let bare = arg.trim_matches(|c| c == '"' || c == '\'');
        if hide && !arg.starts_with('-') {
            // In `Authorization: Bearer x`, the secret comes after the scheme.
            if ["bearer", "basic", "token"].iter().any(|s| bare.eq_ignore_ascii_case(s)) {
                hide_next = true;
                out.push(arg.to_string());
            } else {
                out.push(HIDDEN.into());
            }
            continue;
        }
        if let Some((name, value)) = bare.split_once('=') {
            if !value.is_empty()
                && !name.contains("://")
                && (is_secret_name(name.trim_start_matches('-')) || looks_secret(value))
            {
                out.push(format!("{name}={HIDDEN}"));
                continue;
            }
        }
        if arg.starts_with('-') && is_secret_name(arg.trim_start_matches('-')) {
            hide_next = true;
        }
        if bare.eq_ignore_ascii_case("bearer") {
            hide_next = true;
        }
        // A header, for example `X-Api-Key: value` or `X-Api-Key:value`.
        if let Some((name, value)) = bare.split_once(':') {
            if !value.starts_with("//") && !name.contains(['(', '/']) && is_secret_name(name) {
                if value.is_empty() {
                    hide_next = true;
                } else {
                    out.push(format!("{name}:{HIDDEN}"));
                    continue;
                }
            }
        }
        out.push(if looks_secret(arg) {
            HIDDEN.into()
        } else if arg.contains("://") {
            clean_url(arg)
        } else {
            arg.to_string()
        });
    }
    out.join(" ")
}

/// Hides secrets in one command line.
pub fn clean_command(line: &str) -> String {
    clean_args(line.split_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_values_do_not_show() {
        for (line, bad) in [
            ("srv --api-key abc123 --port 80", "abc123"),
            ("srv --token=abc123", "abc123"),
            ("API_KEY=abc123 srv", "abc123"),
            ("srv sk-ant-REDACTED", "sk-ant"),
            ("curl https://u:pw@x.com/a?key=abc123", "abc123"),
            ("curl https://u:pw@x.com/a?key=abc123", "pw"),
            ("curl -H \"Authorization: Bearer abc123\"", "abc123"),
            ("curl -H 'X-Api-Key: abc123'", "abc123"),
            ("srv --header Authorization:abc123", "abc123"),
        ] {
            assert!(!clean_command(line).contains(bad), "{line} → {}", clean_command(line));
        }
        assert_eq!(clean_command("npx -y pkg@1.0 /Users/a"), "npx -y pkg@1.0 /Users/a");
    }

    #[test]
    fn names() {
        assert!(is_secret_name("ANTHROPIC_API_KEY"));
        assert!(is_secret_name("GITHUB_TOKEN"));
        assert!(!is_secret_name("MAX_OUTPUT_TOKENS"));
        assert!(!is_secret_name("KEYBOARD"));
    }
}
