use crate::{
    domain::{
        remote::prs::{PrGate, PrsSnapshot, RawPr, parse_pr_key, project, unconfigured},
        reviews::{
            Sha,
            gate::{self, Pr},
        },
        settings::Values,
    },
    external::reviews::records,
    paths::Paths,
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{ErrorKind, Read},
    path::Path,
    time::UNIX_EPOCH,
};

const MAX_PULLS_BYTES: usize = 8 * 1024 * 1024;
const MAX_REVIEW_FILES: usize = 64;
const STALE_AFTER_SECS: u64 = 600;

#[derive(Deserialize)]
struct PullsFile {
    before: PullsBefore,
}

#[derive(Deserialize)]
struct PullsBefore {
    prs: BTreeMap<String, PullEntry>,
    #[serde(default)]
    unreadable: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct PullEntry {
    title: String,
    head: String,
    base: String,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    lines: BTreeMap<String, String>,
    #[serde(default)]
    check_failures: Vec<String>,
}

pub(crate) fn collect(paths: &Paths, values: &Values, now_utc: u64) -> Result<PrsSnapshot, String> {
    let dir = paths.orch.state("watchers");
    let pulls_path = dir.join("pulls.json");
    let Some(bytes) = read_optional(&pulls_path)? else {
        return missing_pulls(values, now_utc);
    };
    let file: PullsFile =
        serde_json::from_slice(&bytes).map_err(|err| format!("damaged pulls.json: {err}"))?;
    if !file.before.unreadable.is_empty() && file.before.prs.is_empty() {
        return Err("pulls watcher reported unreadable GitHub data".into());
    }
    let stale_utc = stale_stamp(
        &dir,
        &pulls_path,
        !file.before.unreadable.is_empty(),
        now_utc,
    );
    let home = paths.claude.home();
    let mut raw = Vec::with_capacity(file.before.prs.len());
    for (key, entry) in file.before.prs {
        raw.push(decode_entry(home, &key, entry)?);
    }
    project(&raw, now_utc, stale_utc)
}

fn missing_pulls(values: &Values, now_utc: u64) -> Result<PrsSnapshot, String> {
    let author = values
        .get("ORCH_PR_AUTHOR")
        .map_or("", String::as_str)
        .trim();
    if author.is_empty() {
        Ok(unconfigured(now_utc))
    } else {
        Err("pulls.json is missing".into())
    }
}

fn decode_entry(home: &Path, key: &str, entry: PullEntry) -> Result<RawPr, String> {
    let pr = parse_pr_key(key).ok_or_else(|| format!("invalid PR key in pulls.json: {key}"))?;
    let gate = read_gate(home, &pr, entry.head.trim());
    Ok(RawPr {
        repo: pr.repo,
        number: pr.number,
        title: entry.title,
        head: entry.head,
        base: entry.base,
        owner: entry.owner,
        kinds: entry.lines.into_keys().collect(),
        failures: entry.check_failures,
        gate,
    })
}

fn read_gate(home: &Path, pr: &Pr, head: &str) -> PrGate {
    if Sha::parse("head", head).is_err() {
        return PrGate::default();
    }
    let Ok(dir) = records::dir_in(home, pr, head) else {
        return PrGate::default();
    };
    let defense = read_regular_json(&dir.join("defend.json"))
        .is_some_and(|val| gate::identity(&val, head).is_some());
    let review = has_independent_review(&dir, head);
    PrGate { review, defense }
}

fn has_independent_review(dir: &Path, head: &str) -> bool {
    let author_path = dir.join("author.json");
    if is_symlink(&author_path) {
        return false;
    }
    let Ok(authors) = records::authors(&author_path, head) else {
        return false;
    };
    if authors.is_empty() {
        return false;
    }
    let Ok(entries) = fs::read_dir(dir.join("reviews")) else {
        return false;
    };
    for entry in entries.flatten().take(MAX_REVIEW_FILES) {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Some(rec) = read_regular_json(&path) else {
            continue;
        };
        let Some(id) = gate::identity(&rec, head) else {
            continue;
        };
        let approved = matches!(rec["event"].as_str(), Some("APPROVED" | "COMMENTED"));
        if approved && authors.iter().all(|author| id.independent(author)) {
            return true;
        }
    }
    false
}

fn read_regular_json(path: &Path) -> Option<serde_json::Value> {
    if is_symlink(path) {
        return None;
    }
    records::read(path).ok()
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("cannot open {}: {err}", path.display())),
    };
    let mut buf = Vec::new();
    file.take(MAX_PULLS_BYTES as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    if buf.len() > MAX_PULLS_BYTES {
        return Err("pulls.json exceeds byte cap".into());
    }
    Ok(Some(buf))
}

fn stale_stamp(dir: &Path, pulls_path: &Path, had_unreadable: bool, now_utc: u64) -> Option<u64> {
    let hb = file_mtime(&dir.join("pulls.heartbeat"));
    let fallback = file_mtime(pulls_path).unwrap_or(now_utc);
    let stamp = hb.unwrap_or(fallback);
    if hb.is_none() || had_unreadable || now_utc.saturating_sub(stamp) > STALE_AFTER_SECS {
        Some(stamp)
    } else {
        None
    }
}

fn file_mtime(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

#[cfg(test)]
mod tests;
