use super::super::queue::CAP;
use super::{Row, read_bounded};
use serde::Deserialize;
use std::{fs, io, path::Path};
const MAX_QUEUED_BYTES: u64 = 64 * 1024;
#[derive(Deserialize)]
struct Answer {
    item_id: String,
    generation: Option<serde_json::Number>,
    at: f64,
    #[serde(default)]
    discarded: bool,
    delivered_at: Option<f64>,
    heading: Option<String>,
}

impl Answer {
    fn row(self) -> io::Result<Row> {
        let Some((source, text)) = self
            .item_id
            .split_once('\0')
            .filter(|(s, t)| !s.is_empty() && !t.is_empty())
        else {
            return Err(io::Error::other("invalid answer key"));
        };
        Ok(Row {
            source: source.into(),
            heading: self.heading.unwrap_or_else(|| source.into()),
            text: text.into(),
            display: String::new(),
            id: self.item_id,
            generation: self.generation,
            paused: false,
        })
    }
}

pub(crate) fn read_queued(dir: &Path) -> io::Result<Vec<Row>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut rows = Vec::new();
    let mut count = 0;
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        count += 1;
        if count > CAP {
            return Err(io::Error::other("incomplete queue"));
        }
        let data = read_bounded(&path, MAX_QUEUED_BYTES)?
            .ok_or_else(|| io::Error::other("answer gone"))?;
        let answer: Answer = serde_json::from_slice(&data)?;
        if !answer.discarded && answer.delivered_at.is_none() {
            rows.push((answer.at, answer.row()?));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(rows.into_iter().map(|(_, row)| row).collect())
}
