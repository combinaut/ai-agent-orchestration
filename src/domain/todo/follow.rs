pub(crate) use super::follow_wrap::wrap;
pub(crate) use super::view::{labeled_heading, visible_heading};
use super::{
    State, Wait,
    follow_wrap::{footer_lines, wrap_indented},
    view::entries,
};
use serde_json::Number;

#[derive(Clone)]
pub(crate) struct Row {
    pub source: String,
    pub heading: String,
    pub text: String,
    pub display: String,
    pub id: String,
    pub generation: Option<Number>,
    pub paused: bool,
}

pub(crate) const PANE: &str = "Enter to answer in the pane: ";

impl Row {
    pub(crate) fn in_pane(&self) -> bool {
        self.text.starts_with(PANE)
    }

    pub(crate) fn answerable(&self) -> bool {
        !self.paused && !self.in_pane()
    }

    pub(crate) fn wait(&self) -> Wait<'_> {
        Wait {
            owner: self.source.strip_suffix(".md").unwrap_or(&self.source),
            text: &self.text,
        }
    }
}

impl State {
    pub(crate) fn rows(&self, markdown: &str) -> Vec<Row> {
        let blocked = self
            .first_seen
            .keys()
            .filter_map(|id| id.split_once('\0'))
            .filter_map(|(source, text)| text.starts_with(PANE).then_some(source))
            .collect::<std::collections::BTreeSet<_>>();
        entries(markdown)
            .filter(|(source, _, text, _)| self.presence.visible_wait(source, text))
            .filter_map(|(source, heading, text, age)| {
                let display = age.map_or_else(|| text.into(), |tag| format!("{tag} {text}"));
                let id = format!("{source}\0{text}");
                let generation = self.first_seen.get(&id).cloned();
                (!self.dismissed.contains(&id) && self.review.visible(&id)).then(|| Row {
                    source: source.into(),
                    heading: heading.into(),
                    text: text.into(),
                    display,
                    paused: blocked.contains(source) || self.review.held(&id),
                    id,
                    generation,
                })
            })
            .collect()
    }

    pub(crate) fn dismiss(&mut self, row: &Row) -> bool {
        self.first_seen.get(&row.id) == row.generation.as_ref()
            && self.dismissed.insert(row.id.clone())
    }
}

pub(crate) fn remaining(rows: &[Row], id: &str) -> String {
    let mut last = "";
    let mut out = String::new();
    for row in rows.iter().filter(|r| r.id != id) {
        if last != row.source {
            last = &row.source;
            out.extend(["\n## ", &row.heading, "\n"]);
        }
        out.extend(["- ", &row.display, "\n"]);
    }
    if out.is_empty() {
        "Nothing waits on you.\n".into()
    } else {
        out
    }
}

pub(super) static NONPRINTING: std::sync::LazyLock<Result<regex::Regex, regex::Error>> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"[\p{C}\p{Z}&&[^ ]]"));

pub(crate) fn printable(text: &str) -> String {
    let Ok(pattern) = NONPRINTING.as_ref() else {
        return String::new();
    };
    pattern
        .replace_all(text, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Default)]
pub(crate) struct Page {
    pub index: usize,
    pub selected: usize,
    pub hits: Vec<usize>,
}

impl Page {
    pub(crate) fn screen(
        &mut self,
        rows: &[Row],
        queued: &[String],
        size: (usize, usize),
        footer: &str,
        answer: &[String],
    ) -> String {
        let (width, height) = size;
        let short = width.saturating_sub(1).max(1);
        let queue = queued
            .iter()
            .flat_map(|s| wrap(s, short))
            .take(height.saturating_sub(6))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let base_room = height
            .saturating_sub(3 + queue.len() + answer.len().saturating_sub(1))
            .max(1);
        let (mut lines, status_lines) = if answer.is_empty() {
            footer_lines(self, rows, width, base_room, footer)
        } else {
            (self.paginate(rows, width, base_room).0, Vec::new())
        };
        if rows.is_empty() {
            lines.push("Nothing waits on you.".into());
        }
        lines.extend(queue);
        lines.push(String::new());
        if answer.is_empty() {
            lines.extend(status_lines);
        } else {
            lines.extend_from_slice(answer);
        }
        format!("\x1b[2J\x1b[H{}\n", lines.join("\n"))
    }
    pub(super) fn status_text(&self, total: usize, rows: &[Row], footer: &str) -> String {
        let mut status = if total > 1 {
            format!("page {}/{total}: n next, p prev | ", self.index + 1)
        } else {
            String::new()
        };
        status.push_str(footer);
        if rows.get(self.selected).is_some_and(Row::answerable) {
            status.push_str(" · a answer");
        }
        status
    }
    pub(super) fn paginate(
        &mut self,
        rows: &[Row],
        width: usize,
        room: usize,
    ) -> (Vec<String>, usize) {
        let mut pages = vec![(Vec::new(), Vec::new())];
        for (index, row) in rows.iter().enumerate() {
            let heading = visible_heading(&row.heading, &row.source);
            let body = printable(&format!("{heading}: {}", row.display));
            let prefix = format!("{}. ", index + 1);
            let parts = wrap_indented(&prefix, &body, width);
            let count = parts.len().min(room);
            if pages
                .last()
                .is_some_and(|(_, hits)| hits.len() + count > room)
            {
                pages.push((Vec::new(), Vec::new()));
            }
            if let Some((lines, hits)) = pages.last_mut() {
                lines.extend(parts.into_iter().take(count));
                hits.extend(std::iter::repeat_n(index, count));
            }
        }
        let total = pages.len();
        self.index = self.index.min(total - 1);
        let (lines, hits) = pages.swap_remove(self.index);
        self.hits = hits;
        (lines, total)
    }
}
