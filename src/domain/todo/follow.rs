use super::{State, Wait, view::entries};
use serde_json::Number;
use unicode_width::UnicodeWidthChar;

#[derive(Clone)]
pub(crate) struct Row {
    pub source: String,
    pub heading: String,
    pub text: String,
    pub display: String,
    pub id: String,
    pub generation: Option<Number>,
}

impl Row {
    pub(crate) fn wait(&self) -> Wait<'_> {
        Wait {
            owner: self.source.strip_suffix(".md").unwrap_or(&self.source),
            text: &self.text,
        }
    }
}

impl State {
    pub(crate) fn rows(&self, markdown: &str) -> Vec<Row> {
        entries(markdown)
            .filter_map(|(source, heading, text, age)| {
                let display = age.map_or_else(|| text.into(), |tag| format!("{tag} {text}"));
                let id = format!("{source}\0{text}");
                let generation = self.first_seen.get(&id).cloned();
                (!self.dismissed.contains(&id)).then(|| Row {
                    source: source.into(),
                    heading: heading.into(),
                    text: text.into(),
                    display,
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

pub(crate) fn labeled_heading(name: &str, source: &str) -> String {
    format!("{name} <!-- {source} -->")
}

fn visible_heading<'a>(heading: &'a str, source: &str) -> &'a str {
    heading
        .rsplit_once(" <!-- ")
        .filter(|(_, marker)| marker.strip_suffix(" -->") == Some(source))
        .map_or(heading, |(name, _)| name)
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

pub(crate) fn wrap(line: &str, width: usize) -> Vec<&str> {
    let (mut start, mut column) = (0, 0);
    let mut result = Vec::new();
    for (pos, c) in line.char_indices() {
        let cells = c.width().unwrap_or(0);
        if column + cells > width.max(1) {
            result.push(&line[start..pos]);
            start = pos;
            column = 0;
        }
        column += cells;
    }
    result.push(&line[start..]);
    result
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
        empty: &str,
        queued: &[String],
        size: (usize, usize),
        footer: &str,
        answer: &[String],
    ) -> String {
        let (width, height) = size;
        let short = width.saturating_sub(1).max(1);
        let queue = queued
            .iter()
            .take(height.saturating_sub(6))
            .map(|s| wrap(s, short)[0].to_owned())
            .collect::<Vec<_>>();
        let room = height
            .saturating_sub(3 + queue.len() + answer.len().saturating_sub(1))
            .max(1);
        let (mut lines, total) = self.paginate(rows, width, room);
        if rows.is_empty() {
            lines.push(empty.trim_end().into());
        }
        lines.extend(queue);
        lines.push(String::new());
        let mut status = String::new();
        if total > 1 {
            status = format!("page {}/{total}: n next, p prev | ", self.index + 1);
        }
        status.push_str(footer);
        if self.selected < rows.len() {
            status.push_str(" · a answer selected item");
        }
        if answer.is_empty() {
            lines.push(wrap(&status, short)[0].into());
        } else {
            lines.extend_from_slice(answer);
        }
        format!("\x1b[2J\x1b[H{}\n", lines.join("\n"))
    }
    fn paginate(&mut self, rows: &[Row], width: usize, room: usize) -> (Vec<String>, usize) {
        let mut pages = vec![(Vec::new(), Vec::new())];
        for (index, row) in rows.iter().enumerate() {
            let heading = visible_heading(&row.heading, &row.source);
            let body = printable(&format!("{heading}: {}", row.display));
            let line = format!("{}. {body}", index + 1);
            let parts = wrap(&line, width);
            let count = parts.len().min(room);
            if pages
                .last()
                .is_some_and(|(_, hits)| hits.len() + count > room)
            {
                pages.push((Vec::new(), Vec::new()));
            }
            if let Some((lines, hits)) = pages.last_mut() {
                lines.push(parts[..count].concat());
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
