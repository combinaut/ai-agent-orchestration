use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use super::super::messages::Answer;
use super::{Coverage, Error, Evidence, Identity, Result, Script};

#[derive(Deserialize)]
struct Description {
    id: String,
    #[serde(flatten)]
    identity: Identity,
}

pub(super) fn verdicts(
    script: &Script,
    brief: &str,
    answer: Answer,
    seen: &Coverage,
) -> Result<Evidence> {
    let mut pending = descriptions(brief)?;
    let given = answer
        .verdicts
        .filter(|v| !v.is_empty())
        .ok_or(Error::NoVerdicts)?;
    let mut ids = HashSet::new();
    for entry in given {
        let id = entry.id;
        let (identity, decision) = script
            .entries
            .get(&id)
            .ok_or_else(|| Error::UnknownId(id.clone()))?;
        let described = pending
            .remove(&id)
            .ok_or_else(|| Error::Unassigned(id.clone()))?;
        if seen.validated.contains(&id) {
            return Err(Error::AlreadyJudged(id));
        }
        if &described != identity {
            return Err(Error::FindingMismatch(id));
        }
        if &entry.decision != decision {
            return Err(Error::Decision(id));
        }
        ids.insert(id);
    }
    if !pending.is_empty() {
        return Err(Error::Pending);
    }
    Ok(Evidence::Verdicts(ids))
}

fn descriptions(brief: &str) -> Result<HashMap<String, Identity>> {
    let payload = brief
        .rsplit_once("\n--- Findings ---\n")
        .ok_or(Error::Description)?
        .1;
    let descriptions: Vec<Description> =
        serde_json::from_str(payload).map_err(|_| Error::Description)?;
    let mut pending = HashMap::new();
    for finding in descriptions {
        if pending.insert(finding.id, finding.identity).is_some() {
            return Err(Error::RepeatedDescription);
        }
    }
    Ok(pending)
}
