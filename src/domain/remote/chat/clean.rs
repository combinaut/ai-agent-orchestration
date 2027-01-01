use crate::domain::remote::agents::{is_hidden_control, mask_tokens};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Default)]
struct Plain(String);

impl vte::Perform for Plain {
    fn print(&mut self, c: char) {
        self.0.push(if is_hidden_control(c) { '�' } else { c });
    }
    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' => self.0.push('\n'),
            b'\t' => self.0.push_str("    "),
            _ => self.0.push('�'),
        }
    }
}

const VALUE: &str = r#"(?s:"(?:\\.|[^"\\])*"|'[^']*')|["'][^\n]*|(?:\\.|[^\s;|&])+"#;
const EMPTY_WORD: &str = r#"(?:'[\w-]+[:=]'|"[\w-]+[:=]")(?:\s|[;|&]|$)"#;
const RULES: &[(&str, &str)] = &[
    (r#"(?:cookie|authorization)["']?\s*[:=]\s*"#, r"[^\n]+"),
    (r"bearer\s+", r"\S+"),
    (
        r#"(?:\blet\s+|\btests )?[\w-]*(?:password|secret|token|(?:\b|[_-])pass|secret[_-]?key[_-]?base|master[_-]?key|(?:api|secret(?:[_-]?access)?|private)[_-]?key)["']?\s*[:=]\s*"#,
        VALUE,
    ),
    (r"--password(?:=|\s+)", VALUE),
    (r"\bmysql(?:\s+[^;\s|&]+)*?\s+-p", VALUE),
    (r"[a-z][a-z0-9+.-]*://", r"[^/\s?#@]*:[^/\s?#]*@"),
    ("", r"\beyJ[\w-]*\.[\w-]+\.[\w-]+"),
    ("", r"/(?:Users|home)/[^/\s]+"),
];

fn code(label: &str, value: &str) -> bool {
    if (label == "token: " && matches!(value, "String" | "String,"))
        || (label == "tests pass: " && value == "yes")
    {
        return true;
    }
    if label.ends_with('=') && value == "=" {
        return true;
    }
    label.starts_with("let ")
        && value.strip_suffix("()").is_some_and(|name| {
            !name.is_empty() && name.chars().all(|c| c == '_' || c.is_alphanumeric())
        })
}

fn hide_value(caps: &regex::Captures<'_>) -> String {
    let matched = &caps[0];
    let Some(label) = caps.get(1) else {
        return matched.to_owned();
    };
    let label = label.as_str();
    let value = &matched[label.len()..];
    if code(label, value) {
        return matched.to_owned();
    }

    let suffix = if label.ends_with("://") { "@" } else { "" };
    format!("{label}[hidden]{suffix}")
}

fn abbreviate_home(text: String, home: &str) -> String {
    let home = home.trim_end_matches('/');
    if !home.starts_with('/') || !text.contains(home) {
        return text;
    }
    let mut result = String::with_capacity(text.len());
    let mut start = 0;
    for (pos, _) in text.match_indices(home) {
        let end = pos + home.len();
        if text[end..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace() && !"/'\"`,;:)]}".contains(c))
        {
            continue;
        }
        result.push_str(&text[start..pos]);
        result.push('~');
        start = end;
    }
    result.push_str(&text[start..]);
    result
}

fn compile(&(label, value): &(&str, &str)) -> Result<Regex, regex::Error> {
    let pattern = format!("({label})(?:{value})");
    if value == VALUE {
        Regex::new(&format!("(?im){EMPTY_WORD}|{pattern}"))
    } else {
        Regex::new(&format!("(?im){pattern}"))
    }
}

pub(super) fn clean(raw: &str, home: &str) -> String {
    static SECRETS: LazyLock<Result<Vec<Regex>, regex::Error>> =
        LazyLock::new(|| RULES.iter().map(compile).collect());
    let mut plain = Plain::default();
    vte::Parser::new().advance(&mut plain, raw.replace("\r\n", "\n").as_bytes());
    let Ok(pattern) = &*SECRETS else {
        return "[hidden]".into();
    };
    if plain.0.contains("PRIVATE KEY") || plain.0.contains("-----BEGIN") {
        return "[hidden]".into();
    }
    plain.0 = abbreviate_home(plain.0, home);
    for rule in pattern {
        if rule.is_match(&plain.0) {
            plain.0 = rule.replace_all(&plain.0, hide_value).into_owned();
        }
    }
    mask_tokens(plain.0)
}

#[cfg(test)]
mod tests;
