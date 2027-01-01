use regex::{Captures, Regex};
use std::sync::LazyLock;

/// Words starting with `~/`, `/Users/<name>/` or `/home/<name>/` show only the last path part.
/// At least 16 token characters after `ghp_`, `gho_`, `ghs_`, `ghu_`, `github_pat_`, `sk-`,
/// `xoxb-`, `xoxp-` or `AKIA` mask the token as `[hidden]`. A preceding letter, digit or
/// underscore blocks a match, as does a hyphen for `sk-`.
/// The `sk-` suffix also requires an ASCII digit and an uppercase ASCII letter.
pub(in crate::domain::remote) fn redact_label(raw: &str) -> String {
    let mut label = String::with_capacity(raw.len());
    for part in raw.split_inclusive(char::is_whitespace) {
        let word = part.trim_end();
        let home = word
            .strip_prefix("/Users/")
            .or_else(|| word.strip_prefix("/home/"))
            .and_then(|rest| rest.split_once('/'))
            .is_some_and(|(name, _)| !name.is_empty());
        if home || word.starts_with("~/") {
            label.push_str(
                word.trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or_default(),
            );
        } else {
            label.push_str(word);
        }
        label.push_str(&part[word.len()..]);
    }
    mask_tokens(label)
}

pub(in crate::domain::remote) fn mask_tokens(label: String) -> String {
    static SK: LazyLock<Result<Regex, regex::Error>> =
        LazyLock::new(|| Regex::new(r"(^|[^\pL\d_-])sk-([A-Za-z0-9_-]{16,})"));
    static OTHERS: LazyLock<Result<Regex, regex::Error>> = LazyLock::new(|| {
        Regex::new(r"(^|[^\pL\d_])(?:gh[posu]_|github_pat_|xox[bp]-|AKIA)[A-Za-z0-9_-]{16,}")
    });
    let (Ok(sk), Ok(others)) = (&*SK, &*OTHERS) else {
        return "[hidden]".into();
    };
    let label = if sk.is_match(&label) {
        sk.replace_all(&label, mask_sk).into_owned()
    } else {
        label
    };
    if others.is_match(&label) {
        return others.replace_all(&label, "$1[hidden]").into_owned();
    }
    label
}

fn mask_sk(token: &Captures<'_>) -> String {
    let suffix = token[2].as_bytes();
    if suffix.iter().any(u8::is_ascii_digit) && suffix.iter().any(u8::is_ascii_uppercase) {
        return format!("{}[hidden]", &token[1]);
    }
    token[0].to_owned()
}
