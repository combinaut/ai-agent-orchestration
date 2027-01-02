use super::{Error, Row, Store, fs, io, jump, load, lock, publish, truthy};
use crate::todo::follow::printable;
use serde_json::Value;
use std::{io::Write, os::unix::fs::OpenOptionsExt};

impl Store {
    pub(crate) fn reminder(&mut self, row: &Row, until: Option<f64>) -> Result<(), Error> {
        self.change(|saved| saved.remind(row.wait(), until))?;
        self.flagged.remove(&row.id);
        Ok(())
    }
    pub(crate) fn dismiss(&self, row: &Row) -> Result<&'static str, Error> {
        self.change(|saved| saved.dismiss(row.wait()))?;
        Ok(if self.demo.is_none() && self.log(row).is_err() {
            "removed; it returns only if its text changes (feed not written)"
        } else {
            "removed; it returns only if its text changes"
        })
    }
    fn log(&self, row: &Row) -> io::Result<()> {
        let _guard = lock(&self.feed.with_file_name("coordinator-feed.lock"))?;
        let mut file = fs::File::options()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&self.feed)?;
        let stamp = jiff::ZonedDateTime::now()
            .strftime("%Y-%m-%dT%H:%M:%S%z")
            .to_string();
        let owner = row
            .wait()
            .owner
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("_");
        writeln!(
            file,
            "{stamp} todo: TODO DISMISSED {owner}: {} (start)",
            printable(&row.text)
        )
    }
    pub(crate) fn answer(&self, row: &Row, text: &str) -> Result<&'static str, Error> {
        if self.demo.is_some() {
            return Ok("demo: the answer is not sent");
        }
        self.files.remove(row, Some(text))?;
        Ok("answer queued")
    }
    pub(crate) fn focus(&self, row: &Row) -> String {
        if self.demo.is_some() {
            return "demo: no pane is focused".into();
        }
        if row.in_pane() {
            return jump::jump(&self.herdr, &row.text, row.wait().owner).unwrap_or_else(|e| e);
        }
        jump::target(&self.herdr, row.wait().owner).unwrap_or_else(|e| e)
    }
    pub(crate) fn cancel(&self, id: &str) -> Result<&'static str, Error> {
        let _answers = self.files.queue_lock()?;
        let Some(record) = self
            .files
            .records()?
            .into_iter()
            .find(|r| r["id"] == id && !truthy(&r["discarded"]))
        else {
            return Ok("answer is no longer queued");
        };
        if truthy(&record["delivered_at"]) {
            return Ok("answer was already delivered; it stays");
        }
        if record["sending"]
            .as_i64()
            .is_some_and(|at| jiff::Timestamp::now().as_second().saturating_sub(at) < 60)
        {
            return Ok("answer delivery in progress");
        }
        self.remove_queued(&record)
    }

    fn remove_queued(&self, record: &Value) -> Result<&'static str, Error> {
        let key = record["key"]
            .as_str()
            .filter(|s| !s.is_empty() && !s.contains('/'))
            .ok_or_else(|| io::Error::other("invalid answer key"))?;
        let path = self.files.queue.join(format!("{key}.json"));
        if &serde_json::from_slice::<Value>(&fs::read(&path)?)? != record {
            return Ok("answer is no longer queued");
        }
        if self.demo.is_some() {
            fs::remove_file(path)?;
            return Ok("demo: answer cancelled; the item returns");
        }
        let state = &self.files.state;
        let _guard = super::super::state_lock(state)?;
        let mut saved = load(state)?;
        if let Some(item) = record["item_id"].as_str() {
            saved.restore(item, &record["generation"]);
            publish(state, &serde_json::to_vec(&saved)?)?;
        }
        fs::remove_file(path)?;
        Ok("answer cancelled; the item returns")
    }
}
