pub(super) fn is_commit_link(dest: &str, label: &str) -> bool {
    dest.contains("/commit/") || is_commit_hash(label)
}

fn is_commit_hash(label: &str) -> bool {
    (7..=40).contains(&label.len()) && label.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn extract_reference(dest: &str, label: &str) -> Option<String> {
    if is_pr_tag(label) {
        return Some(label.to_owned());
    }
    is_url(label).then(|| url_reference(dest)).flatten()
}

pub(super) fn url_reference(token: &str) -> Option<String> {
    let clean = token.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | '.' | ';'));
    if !is_url(clean) {
        return None;
    }
    ["/pull/", "/issues/"].into_iter().find_map(|marker| {
        let (_, tail) = clean.rsplit_once(marker)?;
        let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
        (!digits.is_empty()).then(|| format!("#{digits}"))
    })
}

pub(super) fn is_pr_tag(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn is_url(text: &str) -> bool {
    let clean = text.trim_matches(|c: char| matches!(c, '(' | ')' | '<' | '>'));
    clean.starts_with("https://") || clean.starts_with("http://")
}
