use crate::domain::remote::agents::{is_hidden_control, redact_label};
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

const VALUE: &str = r#""(?:\\.|[^"\\\n])*(?:"|$)|'(?:[^'\n])*(?:'|$)|(?:\\.|[^\s;|&])+"#;
const RULES: &[(&str, &str)] = &[
    (r#"(?:cookie|authorization)["']?\s*[:=]\s*"#, r"[^\n]+"),
    (r"bearer\s+", r"\S+"),
    (
        r#"(?:\blet\s+|\btests )?[\w-]*(?:password|secret|token|(?:\b|[_-])pass|secret[_-]?key[_-]?base|master[_-]?key|(?:api|secret(?:[_-]?access)?|private)[_-]?key)["']?\s*[:=]\s*"#,
        VALUE,
    ),
    (r"--password(?:=|\s+)", VALUE),
    (r"\bmysql(?:\s+[^;\s|&]+)*?\s+-p", VALUE),
    (r"[a-z][a-z0-9+.-]*://", r"[^/\s?#@]*:[^/\s?#@]*@"),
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
    let label = &caps[1];
    let matched = &caps[0];
    let value = &matched[label.len()..];
    if code(label, value) {
        return matched.to_owned();
    }

    let suffix = if label.ends_with("://") { "@" } else { "" };
    format!("{label}[hidden]{suffix}")
}

pub(super) fn clean(raw: &str) -> String {
    static SECRETS: LazyLock<Result<Vec<Regex>, regex::Error>> = LazyLock::new(|| {
        RULES
            .iter()
            .map(|(label, value)| Regex::new(&format!("(?im)({label})(?:{value})")))
            .collect()
    });
    let mut plain = Plain::default();
    vte::Parser::new().advance(&mut plain, raw.replace("\r\n", "\n").as_bytes());
    let Ok(pattern) = &*SECRETS else {
        return "[hidden]".into();
    };
    if plain.0.contains("PRIVATE KEY") || plain.0.contains("-----BEGIN") {
        return "[hidden]".into();
    }
    for rule in pattern {
        if rule.is_match(&plain.0) {
            plain.0 = rule.replace_all(&plain.0, hide_value).into_owned();
        }
    }
    redact_label(&plain.0)
}

#[test]
fn masks_after_flattening_and_keeps_readable_lines() {
    let raw = format!(
        "ok\n{}{}\x1b[31m{}\x1b[0m\nBearer sample\npassword=example\nhttps://example.org\u{202e}",
        "gh",
        "p_",
        "a".repeat(20)
    );
    assert_eq!(
        clean(&raw),
        "ok\n[hidden]\nBearer [hidden]\npassword=[hidden]\nhttps://example.org�"
    );
    assert_eq!(
        clean("\x1b]8;;https://example.org\x07words\x1b]8;;\x07"),
        "words"
    );
}

#[test]
fn credentials_keep_their_labels_and_surrounding_text() {
    for (input, expected) in [
        (
            "AWS_SECRET_ACCESS_KEY=sample ok",
            "AWS_SECRET_ACCESS_KEY=[hidden] ok",
        ),
        ("Cookie: session=sample; other=private", "Cookie: [hidden]"),
        ("Authorization: Basic sample", "Authorization: [hidden]"),
        ("/Users/person/src/file", "[hidden]/src/file"),
        ("mysql -psample", "mysql -p[hidden]"),
        ("--password=two\\ words end", "--password=[hidden] end"),
        (
            "AWS_SECRET_ACCESS_KEY=sample; echo done",
            "AWS_SECRET_ACCESS_KEY=[hidden]; echo done",
        ),
        ("SECRET_KEY=sample", "SECRET_KEY=[hidden]"),
        ("PRIVATE_KEY='two words'", "PRIVATE_KEY=[hidden]"),
        (
            "postgres://user:pass@host/db",
            "postgres://[hidden]@host/db",
        ),
        ("https://user:pass@site", "https://[hidden]@site"),
        ("--password sample ok", "--password [hidden] ok"),
        ("--password=sample", "--password=[hidden]"),
        ("mysql -u root -psample db", "mysql -u root -p[hidden] db"),
        ("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJhIn0.signature", "[hidden]"),
        ("a\r\nb", "a\nb"),
        (
            r#"{"client_secret":"sample"}"#,
            r#"{"client_secret":[hidden]}"#,
        ),
    ] {
        assert_eq!(clean(input), expected);
    }
}

#[test]
fn ordinary_commands_and_identifiers_stay_readable() {
    for text in [
        "git log c8bc6b96acb5266350e1482ef4d0701cd1dd5e30",
        "01941f29-7c00-7000-8000-000000000000",
        "src/private_key.rs",
        "https://example.org:8443/path",
        "mkdir -p dir",
        "log <task-notification>",
        "ssh -p 22",
        "A password is required.",
    ] {
        assert_eq!(clean(text), text);
    }
}

#[test]
fn framework_secrets_keep_their_labels() {
    for name in [
        "SECRET_KEY_BASE",
        "RAILS_MASTER_KEY",
        "DB_PASS",
        "APP_DB_PASS",
    ] {
        assert_eq!(
            clean(&format!("{name}=example")),
            format!("{name}=[hidden]")
        );
    }
}

#[test]
fn password_only_urls_hide_credentials() {
    assert_eq!(clean("redis://:pass@host"), "redis://[hidden]@host");
}

#[test]
fn code_tokens_stay_readable() {
    for text in [
        "token: String",
        "token: String,",
        "tests pass: yes",
        "let token = next_token();",
        "password == other",
    ] {
        assert_eq!(clean(text), text);
    }
}

#[test]
fn code_exceptions_are_limited_to_code() {
    assert_eq!(
        clean("let token = fetch_value();"),
        "let token = fetch_value();"
    );
    assert_eq!(clean("DB_PASS=next_token()"), "DB_PASS=[hidden]");
    assert_eq!(clean("password: String"), "password: [hidden]");
    assert_eq!(clean("export PASS=example"), "export PASS=[hidden]");
}
