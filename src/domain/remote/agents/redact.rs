use regex::Regex;
use std::sync::LazyLock;

/// Words starting with `~/`, `/Users/<name>/` or `/home/<name>/` show only the last path part.
/// Tokens with `ghp_`, `gho_`, `ghs_`, `ghu_`, `github_pat_`, `sk-`, `xoxb-`, `xoxp-` or `AKIA` and at least
/// 16 token characters after the prefix become `[hidden]`. Everything else stays visible.
pub(super) fn redact_label(raw: &str) -> String {
    static TOKENS: LazyLock<Result<Regex, regex::Error>> = LazyLock::new(|| {
        Regex::new(r"(?:gh[posu]_|github_pat_|sk-|xox[bp]-|AKIA)[A-Za-z0-9_-]{16,}")
    });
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
    match &*TOKENS {
        Ok(tokens) if tokens.is_match(&label) => {
            tokens.replace_all(&label, "[hidden]").into_owned()
        }
        Ok(_) => label,
        Err(_) => "[hidden]".into(),
    }
}
