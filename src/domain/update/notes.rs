mod parse;
pub(crate) use parse::parse;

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
pub(crate) struct Entry {
    pub(crate) scope: Option<String>,
    pub(crate) text: String,
    pub(crate) reference: Option<String>,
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
        if let Some(reference) = &self.reference {
            line.push(' ');
            line.push_str(reference);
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
            reference: None,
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

pub(super) fn clean_whitespace(text: &str) -> String {
    text.replace(char::is_control, " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
