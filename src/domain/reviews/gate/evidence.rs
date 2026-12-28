use super::{disputes, field};
use crate::domain::reviews::Record;
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Decompress, FlushDecompress, Status};
use serde_json::Value;

pub(crate) const MARKER: &str = "<!-- orch-sweep v1 -->";
const LIMIT: usize = 4 * 1024 * 1024;
fn inflate(text: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(text).ok()?;
    let mut data = Vec::with_capacity(LIMIT + 1);
    let mut z = Decompress::new(true);
    let status = z
        .decompress_vec(&bytes, &mut data, FlushDecompress::Finish)
        .ok()?;
    (status == Status::StreamEnd && z.total_in() == bytes.len() as u64 && data.len() <= LIMIT)
        .then_some(data)
}
pub(crate) fn comment(body: &str) -> Option<Value> {
    if !body.contains(MARKER) {
        return None;
    }
    let block =
        |start: &str, end: &str| body.split_once(start)?.1.split_once(end).map(|pair| pair.0);
    let data: Value = if let Some(text) = block("<!-- orch-sweep-record\n", "\n-->") {
        serde_json::from_str(text).ok()?
    } else if let Some(text) = block("<!-- orch-sweep-record-z\n", "\n-->") {
        serde_json::from_slice(&inflate(text)?).ok()?
    } else {
        serde_json::from_str(block("\x60\x60\x60json\n", "\n\x60\x60\x60")?).ok()?
    };
    (data["tool"] == "orch-sweep").then_some(data)
}
pub(crate) struct Evidence {
    pub id: u64,
    pub data: Value,
}
impl Evidence {
    pub(crate) fn latest<'a>(
        entries: impl Iterator<Item = (u64, &'a Value, &'a str)>,
        url: &str,
        head: &str,
        author: &str,
        own: &str,
        reviewer: &str,
    ) -> Result<Self, String> {
        let trusted = |s: &str| {
            if !own.is_empty() && author != own {
                s == own
            } else {
                !s.is_empty() && (s == author || s == reviewer)
            }
        };
        let record = entries
            .filter(|(_, actor, _)| trusted(&super::login(actor)))
            .filter_map(|(id, _, text)| {
                Some(Self {
                    id,
                    data: comment(text)?,
                })
            })
            .filter(|r| r.data["pr"] == url && r.data["head"] == head && r.data["kind"] == "full")
            .last()
            .ok_or_else(|| {
                format!("no full orch-sweep comment by a trusted login for the exact head {head}")
            })?;
        Record::parse(&record.data.to_string())
            .map_err(|e| format!("the full sweep record of {head}: {e}"))?;
        let count = record.data["slices"].as_u64().unwrap_or_default();
        if count > 50 {
            return Err(format!("{count} slices pass the limit of 50"));
        }
        Ok(record)
    }
    pub(crate) fn base(&self, branch: &str, merge: &str) -> Result<(), String> {
        let base = field(&self.data, "base");
        if base != merge {
            return Err(format!(
                "the PR base changed since the full sweep: it swept from {base}, and {branch} gives {merge}; run orch-sweep run"
            ));
        }
        Ok(())
    }
    pub(crate) fn fixes(&self, body: &str) -> Result<(), String> {
        let disputes = disputes::parse(body);
        let ids = self.data["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["class"] == "fix" && i["dispute"].is_null())
            .map(|i| field(i, "id"))
            .filter(|id| !disputes.contains(&(self.id, (*id).to_owned())))
            .map(|id| format!("{}/{id}", self.id))
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Ok(());
        }
        Err(format!(
            "the full sweep of {} has {} open fix findings; disputes parsed: {}; undisputed: {}",
            field(&self.data, "head"),
            ids.len(),
            disputes.len(),
            ids.join(", ")
        ))
    }
}
