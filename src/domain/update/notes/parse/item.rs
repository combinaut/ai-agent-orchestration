use super::links::{extract_reference, is_commit_link, is_pr_tag, is_url, url_reference};
use crate::domain::update::notes::{Entry, clean_whitespace};

const MAX_ENTRY_CHARS: usize = 512;

#[derive(Default, PartialEq, Eq)]
enum StrongState {
    #[default]
    Idle,
    Leading,
    AwaitColon,
}

#[derive(Default)]
pub(super) struct ItemBuilder {
    scope: Option<String>,
    text: String,
    refs: Vec<String>,
    strong: StrongState,
    strong_buf: String,
    trim_close_paren: bool,
}

impl ItemBuilder {
    pub(super) fn start_strong(&mut self) {
        if self.text.is_empty() && self.scope.is_none() && self.strong == StrongState::Idle {
            self.strong = StrongState::Leading;
            self.strong_buf.clear();
        }
    }

    pub(super) fn end_strong(&mut self) {
        if self.strong != StrongState::Leading {
            return;
        }
        let trimmed = self.strong_buf.trim();
        if let Some(scope) = trimmed.strip_suffix(':').map(clean_whitespace)
            && !scope.is_empty()
        {
            self.scope = Some(scope);
            self.strong_buf.clear();
            self.strong = StrongState::Idle;
            return;
        }
        self.strong = if trimmed.is_empty() {
            StrongState::Idle
        } else {
            StrongState::AwaitColon
        };
    }

    pub(super) fn push_text(&mut self, raw: &str) {
        if self.strong == StrongState::Leading {
            self.strong_buf.push_str(raw);
            return;
        }
        let mut slice = raw;
        if self.strong == StrongState::AwaitColon {
            slice = self.resolve_colon(slice);
        }
        if self.trim_close_paren {
            slice = self.consume_close_paren(slice);
        }
        if self.text.is_empty() {
            slice = slice.trim_start();
        }
        self.text.push_str(slice);
    }

    fn resolve_colon<'a>(&mut self, slice: &'a str) -> &'a str {
        self.strong = StrongState::Idle;
        if let Some(rest) = slice.strip_prefix(':') {
            let scope = clean_whitespace(&self.strong_buf);
            self.strong_buf.clear();
            if !scope.is_empty() {
                self.scope = Some(scope);
                return rest;
            }
        }
        self.text.push_str(&std::mem::take(&mut self.strong_buf));
        slice
    }

    fn consume_close_paren<'a>(&mut self, slice: &'a str) -> &'a str {
        let trimmed = slice.trim_start();
        if trimmed == "," {
            return "";
        }
        if let Some(rest) = trimmed.strip_prefix(')') {
            self.trim_close_paren = false;
            return rest;
        }
        if !trimmed.is_empty() {
            self.trim_close_paren = false;
        }
        slice
    }

    pub(super) fn push_link(&mut self, dest: &str, label: &str) {
        let label = label.trim();
        if is_commit_link(dest, label) {
            self.strip_open_paren();
            return;
        }
        if let Some(reference) = extract_reference(dest, label) {
            self.push_ref(reference);
            self.strip_open_paren();
            return;
        }
        if !is_url(label) {
            self.push_text(label);
        }
    }

    fn strip_open_paren(&mut self) {
        let trimmed = self.text.trim_end();
        if let Some(without_paren) = trimmed.strip_suffix('(') {
            let len = without_paren.trim_end().len();
            self.text.truncate(len);
            self.trim_close_paren = true;
        }
    }

    fn push_ref(&mut self, reference: String) {
        if !self.refs.contains(&reference) {
            self.refs.push(reference);
        }
    }

    pub(super) fn take(&mut self) -> Option<Entry> {
        if self.strong == StrongState::AwaitColon {
            self.text.push_str(&std::mem::take(&mut self.strong_buf));
        }
        self.strong = StrongState::Idle;
        let scope = self.scope.take();
        let raw_text = std::mem::take(&mut self.text);
        let mut refs = std::mem::take(&mut self.refs);
        self.trim_close_paren = false;
        let text = sanitize_body(&raw_text, &mut refs);
        if text.is_empty() || is_changelog_noise(scope.as_deref(), &text) {
            return None;
        }
        let reference = (!refs.is_empty()).then(|| refs.join(" "));
        Some(Entry {
            scope,
            text,
            reference,
            detail: None,
        })
    }
}

fn sanitize_body(raw: &str, refs: &mut Vec<String>) -> String {
    let mut words: Vec<&str> = Vec::new();
    for token in raw.split_whitespace() {
        if let Some(reference) = url_reference(token) {
            record_url_reference(&mut words, refs, reference);
        } else if !is_url(token) {
            words.push(token);
        }
    }
    let joined = clean_whitespace(&words.join(" "));
    let trimmed = strip_trailing_plain_ref(&joined, refs);
    trimmed.chars().take(MAX_ENTRY_CHARS).collect()
}

fn record_url_reference(words: &mut Vec<&str>, refs: &mut Vec<String>, reference: String) {
    if words.last().is_some_and(|w| w.eq_ignore_ascii_case("in")) {
        words.pop();
    }
    if !refs.contains(&reference) {
        refs.push(reference);
    }
}

fn strip_trailing_plain_ref<'a>(text: &'a str, refs: &mut Vec<String>) -> &'a str {
    let Some(prefix) = text.strip_suffix(')') else {
        return text;
    };
    let Some((head, inner)) = prefix.rsplit_once('(') else {
        return text;
    };
    if is_pr_tag(inner) {
        if !refs.iter().any(|r| r == inner) {
            refs.push(inner.to_owned());
        }
        return head.trim_end();
    }
    text
}

fn is_changelog_noise(scope: Option<&str>, text: &str) -> bool {
    scope.is_some_and(|s| s.eq_ignore_ascii_case("full changelog"))
        || text.eq_ignore_ascii_case("full changelog:")
        || text.eq_ignore_ascii_case("full changelog")
}
