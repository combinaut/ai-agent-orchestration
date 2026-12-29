use crate::domain::update::{links::pr_url, notes::Reference};

pub(super) fn is_commit_link(dest: &str, label: &str) -> bool {
    dest.contains("/commit/") || is_commit_hash(label)
}

fn is_commit_hash(label: &str) -> bool {
    (7..=40).contains(&label.len()) && label.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn extract_reference(dest: &str, label: &str) -> Option<Reference> {
    if let Some(digits) = pr_digits(label) {
        return Some(Reference {
            label: label.to_owned(),
            url: pr_url(dest, Some(digits)),
        });
    }
    is_url(label).then(|| url_reference(dest)).flatten()
}

pub(super) fn url_reference(token: &str) -> Option<Reference> {
    let clean = token.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | '.' | ';'));
    if !is_url(clean) {
        return None;
    }
    ["/pull/", "/issues/"].into_iter().find_map(|marker| {
        let (_, tail) = clean.rsplit_once(marker)?;
        let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
        (!digits.is_empty()).then(|| Reference {
            label: format!("#{digits}"),
            url: pr_url(clean, Some(&digits)),
        })
    })
}

pub(super) fn is_pr_tag(text: &str) -> bool {
    pr_digits(text).is_some()
}

fn pr_digits(text: &str) -> Option<&str> {
    text.strip_prefix('#')
        .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn is_url(text: &str) -> bool {
    let clean = text.trim_matches(|c: char| matches!(c, '(' | ')' | '<' | '>'));
    clean.starts_with("https://") || clean.starts_with("http://")
}
