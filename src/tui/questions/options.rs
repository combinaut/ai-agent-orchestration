use super::App;
use crate::domain::questions::text::normalize_spaces;
use ratatui::text::{Line, Span};

impl App {
    pub(super) fn option_line(
        &self,
        line: &mut Line<'_>,
        active: &mut Option<(char, String)>,
    ) -> (Option<char>, bool) {
        if let Some((id, shown)) = self.format_option(line) {
            let incomplete = self
                .doc
                .question
                .option_label(id)
                .is_some_and(|full| shown.len() < full.len());
            *active = incomplete.then_some((id, shown));
            return (Some(id), true);
        }
        if let Some((id, acc)) = active
            && self.continues_option(line, *id, acc)
        {
            return (Some(*id), false);
        }
        *active = None;
        (None, false)
    }

    fn continues_option(&self, line: &mut Line<'_>, id: char, acc: &mut String) -> bool {
        let text = line.to_string();
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.starts_with('━') || trimmed.starts_with('#') {
            return false;
        }
        let Some(original) = self.doc.question.option_label(id) else {
            return false;
        };
        let part = normalize_spaces(trimmed);
        let sep = if original.as_bytes().get(acc.len()) == Some(&b' ') {
            " "
        } else {
            ""
        };
        let joined = format!("{acc}{sep}{part}");
        if !original.starts_with(&joined) {
            return false;
        }
        *acc = joined;
        strip_prefix(line, text.len() - text.trim_start().len());
        line.spans.insert(0, Span::raw("  "));
        true
    }

    fn format_option(&self, line: &mut Line<'_>) -> Option<(char, String)> {
        let text = line.to_string();
        let id = self.doc.question.click(&text)?;
        let label = text.trim_start().get(3..)?.trim_start();
        let shown = normalize_spaces(label);
        strip_prefix(line, text.len() - label.len());
        line.spans.insert(0, Span::raw("  "));
        Some((id, shown))
    }
}

fn strip_prefix(line: &mut Line<'_>, mut prefix: usize) {
    line.spans.retain_mut(|span| {
        let skip = prefix.min(span.content.len());
        prefix -= skip;
        if skip == span.content.len() {
            return false;
        }
        if skip > 0 {
            span.content = span.content[skip..].to_owned().into();
        }
        true
    });
}
