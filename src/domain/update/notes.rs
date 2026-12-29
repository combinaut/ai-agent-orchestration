mod parse;
pub(crate) use parse::parse;

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReleaseNotes {
    pub(crate) sections: Vec<Section>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Section {
    pub(crate) title: Option<String>,
    pub(crate) subtitle: Option<String>,
    pub(crate) items: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reference {
    pub(crate) label: String,
    pub(crate) url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) scope: Option<String>,
    pub(crate) text: String,
    pub(crate) refs: Vec<Reference>,
    pub(crate) detail: Option<String>,
}

impl Entry {
    pub(crate) fn format_plain(&self) -> String {
        let mut line = String::from("• ");
        if let Some(scope) = &self.scope {
            line.push_str(scope);
            line.push_str(": ");
        }
        line.push_str(&self.text);
        for reference in &self.refs {
            line.push(' ');
            line.push_str(&reference.label);
        }
        if let Some(detail) = &self.detail {
            line.push_str("\n  ");
            line.push_str(detail);
        }
        line
    }

    pub(crate) fn from_advice_line(raw: &str) -> Option<Self> {
        let (head, tail) = raw
            .split_once('\n')
            .map_or((raw, None), |(h, t)| (h, Some(t)));
        let head = head.trim();
        let bulleted = head
            .strip_prefix("- ")
            .or_else(|| head.strip_prefix("* "))
            .unwrap_or(head)
            .trim();
        let detail = tail
            .map(clean_whitespace)
            .filter(|detail| !detail.is_empty());
        let (scope, text) = split_advice_scope(bulleted);
        if text.is_empty() && scope.is_none() {
            return None;
        }
        Some(Self {
            scope,
            text,
            refs: Vec::new(),
            detail,
        })
    }
}

impl Section {
    pub(crate) fn heading_plain(&self) -> Option<String> {
        let title = self.title.as_deref()?;
        Some(match self.subtitle.as_deref() {
            Some(sub) => format!("{title} {sub}"),
            None => title.to_owned(),
        })
    }

    pub(crate) fn advice(title: &str, subtitle: Option<&str>, lines: &[String]) -> Option<Self> {
        let items: Vec<_> = lines
            .iter()
            .filter_map(|line| Entry::from_advice_line(line))
            .collect();
        (!items.is_empty()).then(|| Self {
            title: Some(title.to_owned()),
            subtitle: subtitle.map(str::to_owned),
            items,
        })
    }
}

impl ReleaseNotes {
    pub(crate) fn count(&self) -> usize {
        self.sections
            .iter()
            .map(|section| section.items.len())
            .sum()
    }

    pub(crate) fn format_plain(&self, headline: &str, notice: Option<&str>) -> String {
        let mut out = vec![headline.to_owned()];
        for section in &self.sections {
            if section.items.is_empty() {
                continue;
            }
            out.push(String::new());
            if let Some(heading) = section.heading_plain() {
                out.push(heading);
            }
            out.extend(section.items.iter().map(Entry::format_plain));
        }
        if let Some(notice) = notice.map(str::trim).filter(|s| !s.is_empty()) {
            out.push(String::new());
            out.push(notice.to_owned());
        }
        out.join("\n")
    }
}

fn split_advice_scope(text: &str) -> (Option<String>, String) {
    let Some((left, right)) = text.split_once(": ") else {
        return (None, clean_whitespace(text));
    };
    let left = clean_whitespace(left);
    let right = clean_whitespace(right);
    if left.is_empty() || left.len() > 32 || right.is_empty() {
        return (None, clean_whitespace(text));
    }
    (Some(left), right)
}

pub(super) const MAX_ENTRY_CHARS: usize = 512;
const MAX_SCOPE_CHARS: usize = 128;
const MAX_REF_CHARS: usize = 64;

pub(super) fn cap_entry(scope: Option<&str>, text: &str, refs: Vec<Reference>) -> Entry {
    let mut budget = MAX_ENTRY_CHARS.saturating_sub(2);
    let scope = scope.and_then(|s| take_budget(s, MAX_SCOPE_CHARS, 2, &mut budget));
    let refs = cap_refs(refs, &mut budget);
    let text = text.chars().take(budget).collect();
    Entry {
        scope,
        text,
        refs,
        detail: None,
    }
}

fn cap_refs(refs: Vec<Reference>, budget: &mut usize) -> Vec<Reference> {
    let mut kept = Vec::new();
    let mut used = 0usize;
    for reference in refs {
        let len = reference.label.chars().count();
        let next_used = if used == 0 { len } else { used + 1 + len };
        if len == 0 || next_used > MAX_REF_CHARS || len + 1 > *budget {
            break;
        }
        used = next_used;
        *budget = budget.saturating_sub(len + 1);
        kept.push(reference);
    }
    kept
}

fn take_budget(value: &str, cap: usize, sep: usize, budget: &mut usize) -> Option<String> {
    let limit = cap.min(budget.saturating_sub(sep));
    if limit == 0 {
        return None;
    }
    let trimmed: String = value.chars().take(limit).collect();
    *budget = budget.saturating_sub(trimmed.chars().count() + sep);
    Some(trimmed)
}

pub(super) fn clean_whitespace(text: &str) -> String {
    text.replace(char::is_control, " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
