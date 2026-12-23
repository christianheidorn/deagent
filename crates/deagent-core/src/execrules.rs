//! Reads and changes the command rules of Codex (`rules/*.rules`).
//!
//! The files use Starlark, a small language like Python. Codex writes one
//! `prefix_rule(...)` or `network_rule(...)` on each line. A person can write
//! more, so this module understands only simple calls with fixed values.
//! Reference: https://learn.chatgpt.com/docs/agent-configuration/rules

use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Text(String),
    List(Vec<Arg>),
    /// A calculation or a name. This module does not know its value.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    /// The exact text in the file.
    pub text: String,
    pub name: String,
    pub args: Vec<(String, Arg)>,
    /// `true` if the call is on lines of its own, so that a removal is safe.
    pub alone: bool,
    at: Range<usize>,
}

impl Statement {
    pub fn arg(&self, name: &str) -> Option<&Arg> {
        self.args.iter().find(|(n, _)| n == name).map(|(_, a)| a)
    }

    pub fn text_arg(&self, name: &str) -> Option<&str> {
        match self.arg(name) {
            Some(Arg::Text(t)) => Some(t),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Text(String),
    Name(String),
    Sign(char),
}

struct Token {
    kind: Kind,
    at: Range<usize>,
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let start = i;
        i += c.len_utf8();
        let kind = if c.is_whitespace() {
            continue;
        } else if c == '#' {
            i = text[i..].find('\n').map_or(text.len(), |n| i + n);
            continue;
        } else if c == '"' || c == '\'' {
            let (value, end) = string(text, start, c);
            i = end;
            Kind::Text(value)
        } else if c.is_alphanumeric() || c == '_' {
            let end = text[start..].find(|c: char| !c.is_alphanumeric() && c != '_').map_or(text.len(), |n| start + n);
            i = end;
            Kind::Name(text[start..end].to_string())
        } else {
            Kind::Sign(c)
        };
        out.push(Token { kind, at: start..i });
    }
    out
}

/// Reads the string that starts at `start`. Gives its value and its end.
fn string(text: &str, start: usize, quote: char) -> (String, usize) {
    let long = text[start..].starts_with(&String::from(quote).repeat(3));
    let marks = if long { 3 } else { 1 };
    let end_mark = String::from(quote).repeat(marks);
    let mut value = String::new();
    let mut i = start + marks;
    while let Some(c) = text[i..].chars().next() {
        if text[i..].starts_with(&end_mark) {
            return (value, i + marks);
        }
        i += c.len_utf8();
        if c != '\\' {
            value.push(c);
            continue;
        }
        let Some(next) = text[i..].chars().next() else { break };
        i += next.len_utf8();
        match next {
            'n' => value.push('\n'),
            't' => value.push('\t'),
            '\n' => {}
            c if "\\\"'/".contains(c) => value.push(c),
            c => value.extend(['\\', c]),
        }
    }
    (value, text.len())
}

/// Finds all calls that are not in another call.
pub fn statements(text: &str) -> Vec<Statement> {
    let tokens = tokens(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let call = match (&tokens[i].kind, tokens.get(i + 1).map(|t| &t.kind)) {
            (Kind::Name(name), Some(Kind::Sign('('))) => Some(name.clone()),
            _ => None,
        };
        let Some(name) = call else {
            i += 1;
            continue;
        };
        let Some(end) = closing(&tokens, i + 1) else { break };
        let at = tokens[i].at.start..tokens[end].at.end;
        let line = &text[..at.start];
        let rest = text[at.end..].lines().next().unwrap_or("").trim();
        out.push(Statement {
            text: text[at.clone()].to_string(),
            name,
            args: arguments(&tokens[i + 2..end]),
            alone: (line.is_empty() || line.ends_with('\n')) && (rest.is_empty() || rest.starts_with('#')),
            at,
        });
        i = end + 1;
    }
    out
}

/// The position of the sign that closes the one at `open`.
fn closing(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, t) in tokens.iter().enumerate().skip(open) {
        match t.kind {
            Kind::Sign('(' | '[' | '{') => depth += 1,
            Kind::Sign(')' | ']' | '}') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits at the commas that are not in brackets.
fn parts(tokens: &[Token]) -> Vec<&[Token]> {
    let mut depth = 0;
    tokens
        .split(|t| {
            match t.kind {
                Kind::Sign('(' | '[' | '{') => depth += 1,
                Kind::Sign(')' | ']' | '}') => depth -= 1,
                _ => {}
            }
            depth == 0 && t.kind == Kind::Sign(',')
        })
        .filter(|p| !p.is_empty())
        .collect()
}

fn arguments(tokens: &[Token]) -> Vec<(String, Arg)> {
    parts(tokens)
        .into_iter()
        .filter_map(|p| match (&p[0].kind, p.get(1).map(|t| &t.kind)) {
            (Kind::Name(name), Some(Kind::Sign('='))) => Some((name.clone(), value(&p[2..]))),
            _ => None,
        })
        .collect()
}

fn value(tokens: &[Token]) -> Arg {
    match tokens {
        [Token { kind: Kind::Text(t), .. }] => Arg::Text(t.clone()),
        [Token { kind: Kind::Sign('['), .. }, inner @ .., Token { kind: Kind::Sign(']'), .. }] => {
            Arg::List(parts(inner).into_iter().map(value).collect())
        }
        _ => Arg::Other,
    }
}

/// Removes the statement with this exact text, and its line.
pub fn remove(text: &mut String, statement: &str) -> bool {
    let Some(at) = statements(text).into_iter().find(|s| s.alone && s.text == statement).map(|s| s.at) else {
        return false;
    };
    let end = text[at.end..].find('\n').map_or(text.len(), |n| at.end + n + 1);
    text.replace_range(at.start..end, "");
    true
}

/// Puts a statement back at the end. The order of the rules has no effect.
pub fn append(text: &mut String, statement: &str) -> bool {
    if statements(text).iter().any(|s| s.text == statement) {
        return false;
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(statement);
    text.push('\n');
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"# prefix_rule(pattern=["no"], decision="allow")
prefix_rule(pattern=["git", "push"], decision="allow")
network_rule(host="api.github.com", protocol="https", decision="allow", justification="It's (ok), \"yes\"")

prefix_rule(
    # A comment with ) in it.
    pattern = ["gh", "pr", ["view", 'list']],
    decision = "prompt", # ask
    match = ["gh pr view 1", "gh pr list"],
)  # end
RULES = [prefix_rule(pattern=["ls"])]
for x in ["a"]:
    prefix_rule(pattern=[x], decision="allow")
prefix_rule(pattern=["cat"])"#;

    fn list(items: &[&str]) -> Arg {
        Arg::List(items.iter().map(|t| Arg::Text(t.to_string())).collect())
    }

    #[test]
    fn simple_calls_have_values() {
        let s = statements(TEXT);
        assert_eq!(s.len(), 6);
        assert_eq!(s[0].arg("pattern"), Some(&list(&["git", "push"])));
        assert_eq!(s[1].text_arg("justification"), Some("It's (ok), \"yes\""));
        let Some(Arg::List(p)) = s[2].arg("pattern") else { panic!() };
        assert_eq!(p[2], list(&["view", "list"]));
        assert_eq!(s[2].text_arg("decision"), Some("prompt"));
        assert_eq!(s.iter().map(|s| s.alone).collect::<Vec<_>>(), [true, true, true, false, false, true]);
        assert_eq!(s[4].arg("pattern"), Some(&Arg::List(vec![Arg::Other])));
    }

    #[test]
    fn a_removal_takes_only_one_statement() {
        let mut text = TEXT.to_string();
        for s in statements(TEXT).iter().filter(|s| s.alone) {
            assert!(remove(&mut text, &s.text), "{}", s.text);
        }
        assert_eq!(
            text,
            "# prefix_rule(pattern=[\"no\"], decision=\"allow\")\n\nRULES = [prefix_rule(pattern=[\"ls\"])]\nfor x in [\"a\"]:\n    prefix_rule(pattern=[x], decision=\"allow\")\n"
        );
        assert!(!remove(&mut text, "prefix_rule(pattern=[\"ls\"])"));
        assert!(append(&mut text, "prefix_rule(pattern=[\"cat\"])"));
        assert!(!append(&mut text, "prefix_rule(pattern=[\"cat\"])"));
        assert!(text.ends_with("prefix_rule(pattern=[\"cat\"])\n"));
    }

    #[test]
    fn damaged_text_does_not_stop_the_app() {
        for t in ["prefix_rule(", "\"", "'''", "a(b", "prefix_rule(pattern=[\"é\", )", "\\", "x)", "[(])"] {
            statements(t);
        }
    }
}
