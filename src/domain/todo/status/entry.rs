use super::space;

pub(super) struct Entry {
    text: String,
    informal: bool,
    indent: usize,
}

impl Entry {
    fn continue_with(&mut self, text: &str, indent: usize, bullet: bool) {
        if bullet && text.contains('?') && self.text.ends_with(':') && !self.text.contains('?') {
            self.text.clear();
            self.indent = indent;
        } else {
            self.text.push(' ');
        }
        self.text.push_str(text);
        self.informal = true;
    }

    pub(super) fn visible(
        self,
        notify: &mut impl FnMut(&str),
        open: &std::collections::BTreeSet<String>,
    ) -> Option<String> {
        use super::super::question;
        let text = super::super::target::qualify(&self.text, open).unwrap_or(self.text);
        if empty_note(&text) {
            return None;
        }
        let note = question::note(&text);
        if self.informal || note || question::malformed(&text) {
            notify(&text);
        }
        (!note || question::request(&text)).then_some(text)
    }
}

pub(super) fn append(entries: &mut Vec<Entry>, line: &str) {
    let trimmed = line.trim_start_matches(space);
    let body = bullet(trimmed);
    let text = body
        .unwrap_or(trimmed)
        .split(space)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        return;
    }
    let indented = trimmed != line;
    let indent = line.len() - trimmed.len();
    if let Some(entry) = entries.last_mut()
        && (indent > entry.indent || (indented && body.is_none()))
    {
        entry.continue_with(&text, indent, body.is_some());
        return;
    }
    let informal = indented
        || body.is_none()
        || trimmed.starts_with("+ ")
        || trimmed
            .split_once(") ")
            .is_some_and(|(n, _)| n.parse::<u16>().is_ok());
    entries.push(Entry {
        text,
        informal,
        indent,
    });
}

fn bullet(line: &str) -> Option<&str> {
    line.strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("+ "))
        .or_else(|| {
            line.split_once(['.', ')'])
                .filter(|(n, _)| n.parse::<u16>().is_ok())
                .and_then(|(_, body)| body.strip_prefix(' '))
        })
}

fn empty_note(text: &str) -> bool {
    let marker = text
        .trim_matches(|c| " ()[]{}.,;:!…".contains(c))
        .to_ascii_lowercase();
    if matches!(
        marker.as_str(),
        "no open questions right now"
            | "no open questions for you"
            | "nothing waits on you"
            | "no decisions needed"
            | "nothing to decide"
            | "no open questions"
            | "no pending questions"
            | "none right now, all merged"
    ) {
        return true;
    }
    let (word, qualifier) = marker.split_once(' ').unwrap_or((&marker, ""));
    matches!(word, "none" | "nothing" | "n/a" | "-")
        && matches!(
            qualifier,
            "" | "now" | "yet" | "open" | "right now" | "at the moment" | "from the user"
        )
}
