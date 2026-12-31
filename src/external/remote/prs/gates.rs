use super::{Pr, PrGate, Reading, bytes, records};
use crate::domain::reviews::gate::Identity;
use serde::Deserialize;
use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};

#[derive(Deserialize)]
struct Record {
    head: String,
    #[serde(flatten)]
    identity: Identity,
    event: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Authors {
    Group {
        head: String,
        authors: Vec<Identity>,
    },
    Single(Record),
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> std::io::Result<Option<T>> {
    match bytes(path, 65536) {
        Ok(data) => Ok(Some(serde_json::from_slice(&data)?)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn review(dir: &Path, head: &str) -> Option<bool> {
    let authors = match read(&dir.join("author.json")).ok()? {
        Some(Authors::Group { head: h, authors }) if h == head => authors,
        Some(Authors::Single(r)) if r.head == head => vec![r.identity],
        None => return Some(false),
        _ => return None,
    };
    if authors.is_empty() || !authors.iter().all(Identity::valid) {
        return None;
    }
    approvals(dir, head, &authors)
}
fn approvals(dir: &Path, head: &str, authors: &[Identity]) -> Option<bool> {
    let entries = match fs::read_dir(dir.join("reviews")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Some(false),
        Err(_) => return None,
    };
    let mut approved = false;
    for (i, entry) in entries.enumerate() {
        if i >= 64 {
            return None;
        }
        let path = entry.ok()?.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let rec = read::<Record>(&path).ok()??;
        if rec.head != head || !rec.identity.valid() {
            return None;
        }
        approved |= matches!(rec.event?.as_str(), "APPROVED" | "COMMENTED")
            && authors.iter().all(|a| rec.identity.independent(a));
    }
    Some(approved)
}

fn defense(dir: &Path, head: &str) -> Option<bool> {
    match read::<Record>(&dir.join("defend.json")).ok()? {
        None => Some(false),
        Some(r) if r.head == head && r.identity.valid() => Some(true),
        Some(_) => None,
    }
}

#[derive(Default)]
struct Evidence {
    review: Reading<bool>,
    defense: Reading<bool>,
}
fn proven(
    cache: &mut Reading<bool>,
    value: Option<bool>,
    now: u64,
    failures: &mut Vec<(&'static str, u64)>,
) -> bool {
    let lost = matches!(
        cache,
        Reading::Live(true) | Reading::Stale { last: true, .. }
    ) && value == Some(false);
    cache.update(value.filter(|_| !lost), "Gate records", now, failures);
    matches!(cache, Reading::Live(true))
}
#[derive(Default)]
pub(super) struct Gates(BTreeMap<String, Evidence>);
impl Gates {
    pub(super) fn refresh(
        &mut self,
        home: &Path,
        rows: &mut [super::PrItem],
        now: u64,
        failures: &mut Vec<(&'static str, u64)>,
    ) {
        let mut next = BTreeMap::new();
        for row in rows {
            let key = format!("{}#{}:{}", row.repo, row.number, row.head);
            let mut reading = self.0.remove(&key).unwrap_or_default();
            let pr = Pr {
                repo: row.repo.clone(),
                number: row.number,
            };
            let Ok(dir) = records::dir_in(home, &pr, &row.head) else {
                continue;
            };
            row.gate = PrGate {
                review: proven(&mut reading.review, review(&dir, &row.head), now, failures),
                defense: proven(
                    &mut reading.defense,
                    defense(&dir, &row.head),
                    now,
                    failures,
                ),
            };
            next.insert(key, reading);
        }
        self.0 = next;
    }
}
