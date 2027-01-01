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

pub(super) fn clean(raw: &str) -> String {
    static SECRETS: LazyLock<Result<Regex, regex::Error>> = LazyLock::new(|| {
        Regex::new(
            r#"(?i)(?:bearer\s+|(?:cookie|authorization|[\w-]*(?:password|secret|token|api[_-]?key))["']?\s*[:=]\s*)[^\n]+|/Users/[^/\s]+|/home/[^/\s]+"#,
        )
    });
    let mut plain = Plain::default();
    vte::Parser::new().advance(&mut plain, raw.as_bytes());
    let Ok(pattern) = &*SECRETS else {
        return "[hidden]".into();
    };
    if plain.0.contains("PRIVATE KEY") || plain.0.contains("-----BEGIN") {
        return "[hidden]".into();
    }
    let masked = pattern.replace_all(&plain.0, "[hidden]");
    redact_label(&masked)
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
        "ok\n[hidden]\n[hidden]\n[hidden]\nhttps://example.org�"
    );
    assert_eq!(
        clean("\x1b]8;;https://example.org\x07words\x1b]8;;\x07"),
        "words"
    );
}
