use super::{Files, Labels, load, publish, state_lock};
use crate::domain::todo::{
    Error, Source,
    follow::{Row, printable, remaining},
    truthy,
};
use serde_json::Value;
use std::{
    fs, io,
    time::{Duration, Instant, SystemTime},
};

pub(super) const CAP: usize = 200;

fn stamp(at: f64) -> Option<String> {
    let time = jiff::Timestamp::try_from(
        SystemTime::UNIX_EPOCH.checked_add(Duration::try_from_secs_f64(at).ok()?)?,
    )
    .ok()?;
    Some(
        time.to_zoned_datetime(jiff::tz::TimeZone::system())
            .strftime("%H:%M")
            .to_string(),
    )
}

fn description(record: &Value, labels: &Labels) -> Option<String> {
    let stamp = stamp(record["at"].as_f64()?)?;
    let reason = printable(record["failure"].as_str().unwrap_or_default());
    let suffix = if reason.is_empty() {
        String::new()
    } else {
        format!(" ({reason})")
    };
    let field = |key: &str| printable(record[key].as_str().unwrap_or_default());
    Some(format!(
        "Not delivered yet, queued {stamp}{suffix}: {}: {} = {}",
        printable(labels.name(record["architect"].as_str().unwrap_or_default())),
        field("text"),
        field("answer")
    ))
}

impl Files {
    pub(super) fn records(&self) -> io::Result<Vec<Value>> {
        let entries = match fs::read_dir(&self.queue) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        entries
            .map(|e| e.map(|v| v.path()))
            .filter(|p| {
                p.as_ref()
                    .map_or(true, |p| p.extension().is_some_and(|s| s == "json"))
            })
            .take(CAP)
            .map(|path| Ok(serde_json::from_slice(&fs::read(path?)?)?))
            .collect()
    }

    pub(super) fn queued(&self, herdr: &str) -> Vec<String> {
        let mut records = self.records().unwrap_or_default();
        records.retain(|r| !truthy(&r["delivered_at"]) && !truthy(&r["discarded"]));
        records.sort_by(|a, b| {
            a["at"]
                .as_f64()
                .partial_cmp(&b["at"].as_f64())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let labels = Labels::read(
            herdr,
            records.iter().filter_map(|r| r["architect"].as_str()),
        );
        records
            .iter()
            .filter_map(|r| description(r, &labels))
            .collect()
    }

    pub(super) fn queue_lock(&self) -> io::Result<fs::File> {
        fs::create_dir_all(&self.questions)?;
        let file = fs::File::options()
            .append(true)
            .create(true)
            .open(self.questions.join(".answers.lock"))?;
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(fs::TryLockError::Error(e)) => return Err(e),
                Err(_) if Instant::now() >= deadline => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "question lock wait timed out",
                    ));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    pub(super) fn remove(&self, row: &Row, answer: Option<&str>) -> Result<(), Error> {
        let _queue = answer.map(|_| self.queue_lock()).transpose()?;
        let _lock = state_lock(&self.state)?;
        let mut saved = load(&self.state)?;
        let rows = saved.rows(&fs::read_to_string(&self.output)?);
        if answer.is_some() && rows.iter().any(|r| r.id == row.id && !r.answerable()) {
            return Err(io::Error::other("Press Enter to answer in the pane").into());
        }
        if !rows.iter().any(|r| r.id == row.id) || !saved.dismiss(row) {
            return Err(
                io::Error::other("stale answer: item changed; refresh and answer again").into(),
            );
        }
        if let Some(text) = answer {
            self.enqueue(row, text)?;
        }
        publish(&self.state, &serde_json::to_vec(&saved)?)?;
        publish(&self.output, remaining(&rows, &row.id).as_bytes())
    }

    fn enqueue(&self, row: &Row, answer: &str) -> Result<(), Error> {
        let owner = row.source.strip_suffix(".md").unwrap_or(&row.source);
        if owner.is_empty()
            || matches!(owner, "." | "..")
            || owner.contains('/')
            || owner.contains(": ")
        {
            return Err(io::Error::other("invalid architect name").into());
        }
        let raw = fs::read_to_string(self.status.join(&row.source)).unwrap_or_default();
        if row.generation.is_none()
            || !matches!(Source::parse(&row.source,&raw),Source::Read(items) if items.iter().any(|i|i.id==row.id))
        {
            return Err(io::Error::other(
                "item changed or its status file is unreadable; refresh the list",
            )
            .into());
        }
        self.check_capacity(row)?;
        self.write_answer(owner, row, answer)
    }
    fn check_capacity(&self, row: &Row) -> Result<(), Error> {
        let records = self.records()?;
        if records.iter().any(|r| {
            r["item_id"] == row.id
                && r["generation"].as_f64()
                    == row.generation.as_ref().and_then(serde_json::Number::as_f64)
        }) {
            return Err(io::Error::other("an answer is already queued for this item").into());
        }
        if records.len() >= CAP {
            return Err(io::Error::other(
                "to-do answer capacity reached; try after delivery or a status change",
            )
            .into());
        }
        Ok(())
    }
    fn write_answer(&self, owner: &str, row: &Row, answer: &str) -> Result<(), Error> {
        let key = format!("{:032x}{:032x}", random()?, random()?);
        let id = format!("todo-{:032x}", random()?);
        let at = SystemTime::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_secs_f64();
        let record = serde_json::json!({
            "id": id,
            "key": key,
            "item_id": row.id,
            "generation": row.generation,
            "architect": owner,
            "heading": crate::domain::todo::follow::visible_heading(&row.heading, &row.source),
            "text": row.text,
            "answer": answer.split_whitespace().collect::<Vec<_>>().join(" "),
            "at": at,
        });
        publish(
            &self.queue.join(format!("{key}.json")),
            &serde_json::to_vec(&record)?,
        )
    }
}

fn random() -> io::Result<u128> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(u128::from_ne_bytes(bytes))
}
