use csv::{ReaderBuilder, StringRecord};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Session {
    pub(super) label: String,
    pub(super) cost: Option<f64>,
    pub(super) model: String,
    pub(super) date: String,
}

struct Columns {
    id: usize,
    date: usize,
    label: usize,
    cost: usize,
    model: usize,
}

impl Columns {
    fn from_header(header: &StringRecord, text: &str) -> Self {
        let index = |key: &str| {
            if text.starts_with(['\r', '\n']) {
                return usize::MAX;
            }
            header
                .as_byte_record()
                .iter()
                .rposition(|k| k == key.as_bytes())
                .filter(|i| *i != 0 || !text.starts_with('\u{feff}'))
                .unwrap_or(usize::MAX)
        };
        Self {
            id: index("session_id"),
            date: index("closed_at"),
            label: index("workspace_label"),
            cost: index("cost_usd"),
            model: index("model"),
        }
    }

    fn session<'a>(&self, cells: &'a StringRecord) -> Option<(&'a str, Session)> {
        let field = |i| cells.get(i).unwrap_or_default();
        let id = field(self.id);
        let date = field(self.date);
        if id.is_empty() || date == "closed_at" {
            return None;
        }
        Some((
            id,
            Session {
                label: field(self.label).into(),
                cost: price(field(self.cost)),
                date: date.into(),
                model: field(self.model).into(),
            },
        ))
    }
}

fn price(text: &str) -> Option<f64> {
    let text = text.trim();
    let bytes = text.as_bytes();
    let parsed = if text.contains('_') {
        let digit = |i| bytes.get(i).is_some_and(u8::is_ascii_digit);
        if !text
            .match_indices('_')
            .all(|(i, _)| digit(i.wrapping_sub(1)) && digit(i + 1))
        {
            return None;
        }
        text.replace('_', "").parse::<f64>()
    } else {
        text.parse::<f64>()
    };
    parsed.ok().filter(|x| x.is_finite())
}

pub(super) fn sessions(text: &str) -> Option<Vec<Session>> {
    let mut reader = ReaderBuilder::new()
        .delimiter(b'\t')
        .quoting(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let parsed_header = reader.headers().ok()?;
    if !valid(parsed_header) {
        return None;
    }
    let columns = Columns::from_header(parsed_header, text);
    let mut last = HashMap::new();
    let mut rows = Vec::new();
    let mut cells = StringRecord::new();
    while reader.read_record(&mut cells).ok()? {
        if !valid(&cells) {
            return None;
        }
        let Some((id, session)) = columns.session(&cells) else {
            continue;
        };
        let slot = *last.entry(id.to_owned()).or_insert_with(|| {
            rows.push(Session::default());
            rows.len() - 1
        });
        rows[slot] = session;
    }
    Some(rows)
}

fn valid(record: &StringRecord) -> bool {
    record.iter().all(|s| s.chars().count() <= 131_072)
}
