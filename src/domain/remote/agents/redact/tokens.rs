use super::trim_punct;

const SECRET_KEY_PARTS: &[&str] = &[
    "secret",
    "token",
    "key",
    "apikey",
    "password",
    "passwd",
    "pass",
    "pwd",
    "auth",
    "authorization",
    "credential",
    "credentials",
    "cred",
    "cookie",
    "session",
    "bearer",
    "jwt",
    "oauth",
    "private",
    "dsn",
    "cert",
    "signature",
    "hmac",
    "pat",
];

const VENDOR_PREFIXES: &[(&str, usize)] = &[
    ("sk-", 10),
    ("ghp_", 8),
    ("gho_", 8),
    ("ghu_", 8),
    ("ghs_", 8),
    ("ghr_", 8),
    ("github_pat_", 15),
    ("xoxb-", 9),
    ("xoxp-", 9),
    ("xoxa-", 9),
    ("xoxr-", 9),
    ("xoxs-", 9),
    ("glpat-", 10),
    ("npm_", 10),
    ("pypi-", 10),
    ("aiza", 12),
];

pub(super) fn is_auth_scheme(word: &str) -> bool {
    matches!(
        trim_punct(word).to_ascii_lowercase().as_str(),
        "bearer" | "basic"
    )
}

pub(super) fn is_auth_payload(word: &str) -> bool {
    let core = trim_punct(word);
    if is_token_shape(core) {
        return true;
    }
    let bytes = core.as_bytes();
    if bytes.len() < 8 || !bytes.iter().all(|b| is_token_byte(*b)) {
        return false;
    }
    let has_digit = bytes.iter().any(u8::is_ascii_digit);
    let inner_upper = bytes[1..].iter().any(u8::is_ascii_uppercase);
    core.ends_with('=') || has_digit || (bytes.len() >= 12 && inner_upper)
}

fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'.' | b'_' | b'-')
}

pub(super) fn is_secret_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower
        .split(['_', '-', '.', ':'])
        .any(|part| SECRET_KEY_PARTS.contains(&part))
        || [
            "secret",
            "token",
            "passwd",
            "password",
            "apikey",
            "credential",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
}

pub(super) fn is_token_shape(text: &str) -> bool {
    if text.starts_with("eyJ") && text.len() >= 16 && text.split('.').count() == 3 {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("-----begin") {
        return true;
    }
    let aws = (lower.starts_with("akia") || lower.starts_with("asia"))
        && lower.len() >= 16
        && lower.bytes().all(|b| b.is_ascii_alphanumeric());
    aws || VENDOR_PREFIXES
        .iter()
        .any(|(prefix, min_len)| lower.len() >= *min_len && lower.starts_with(prefix))
}
