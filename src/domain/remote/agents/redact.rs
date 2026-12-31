mod tokens;

use tokens::{is_auth_payload, is_auth_scheme, is_secret_key, is_token_shape};

pub(super) const PUNCT: &[char] = &[
    '"', '\'', '`', '(', ')', '[', ']', '{', '}', '<', '>', ',', ';', ':', '.', '!', '?',
];
const DELIMS: &[char] = &['(', ')', '[', ']', '{', '}', '"', '\'', ',', ';'];

pub(crate) fn redact_label(raw: &str) -> String {
    let words: Vec<&str> = raw.split_whitespace().collect();
    let mut kept = Vec::with_capacity(words.len());
    let mut changed = false;
    let mut i = 0;
    while i < words.len() {
        if is_auth_pair(&words, i) {
            changed = true;
            i += 2;
            continue;
        }
        if is_private_word(words[i]) {
            changed = true;
            i += 1;
            continue;
        }
        kept.push(words[i]);
        i += 1;
    }
    if changed {
        kept.join(" ")
    } else {
        raw.to_owned()
    }
}

pub(super) fn trim_punct(word: &str) -> &str {
    word.trim_matches(PUNCT)
}

fn is_auth_pair(words: &[&str], index: usize) -> bool {
    is_auth_scheme(words[index]) && words.get(index + 1).is_some_and(|w| is_auth_payload(w))
}

fn is_private_word(word: &str) -> bool {
    let core = trim_punct(word);
    if core.is_empty() {
        return false;
    }
    is_private_atom(core)
        || core
            .split(DELIMS)
            .any(|p| !p.is_empty() && is_private_atom(p))
        || has_colon_secret(core)
}

fn has_colon_secret(core: &str) -> bool {
    let parts: Vec<&str> = core.split(':').collect();
    if parts.len() < 2 {
        return false;
    }
    parts
        .windows(2)
        .any(|p| is_auth_scheme(p[0]) && is_auth_payload(p[1]))
        || parts.iter().any(|part| {
            let p = trim_punct(part);
            !p.is_empty() && (is_path(p) || is_token_shape(p) || is_secret_kv(p))
        })
}

fn is_private_atom(text: &str) -> bool {
    is_path(text) || is_secret_kv(text) || is_token_shape(text) || has_url_creds(text)
}

fn is_path(raw: &str) -> bool {
    let text = raw.strip_prefix("file://").unwrap_or(raw);
    if text.starts_with("~/") || text.starts_with("~\\") || is_tilde_user_path(text) {
        return true;
    }
    if let Some(rest) = text.strip_prefix('/') {
        return !rest.is_empty() && (rest.contains('/') || is_unix_root(rest));
    }
    is_windows_path(text)
}

fn is_unix_root(segment: &str) -> bool {
    matches!(
        segment.to_ascii_lowercase().as_str(),
        "users" | "home" | "etc" | "var" | "tmp" | "private" | "root" | "volumes" | "opt"
    )
}

fn is_tilde_user_path(text: &str) -> bool {
    let Some((user, tail)) = text
        .strip_prefix('~')
        .and_then(|r| r.split_once(['/', '\\']))
    else {
        return false;
    };
    !user.is_empty()
        && !tail.is_empty()
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn is_windows_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    drive || text.starts_with("\\\\")
}

fn is_secret_kv(text: &str) -> bool {
    let Some((key, val)) = text.split_once('=') else {
        return false;
    };
    let (key, val) = (trim_punct(key), trim_punct(val));
    !key.is_empty()
        && !val.is_empty()
        && (is_secret_key(key)
            || is_env(key)
            || is_path(val)
            || is_token_shape(val)
            || has_url_creds(val))
}

fn has_url_creds(text: &str) -> bool {
    let Some((_, rest)) = text.split_once("://") else {
        return false;
    };
    rest.split('/')
        .next()
        .unwrap_or("")
        .split_once('@')
        .is_some_and(|(user, host)| user.contains(':') && !host.is_empty())
}

fn is_env(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_uppercase())
        && key
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
}
