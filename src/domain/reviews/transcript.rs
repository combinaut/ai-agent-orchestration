use std::collections::{HashMap, HashSet};

use super::messages::{self, Answer, Exchange};
use serde::Deserialize;

use super::record::{Identity, Script};
use super::{Candidate, Coverage, Error, Record, Result, Source};

#[derive(Clone, Copy)]
pub(super) enum Role {
    Validator,
    Sweep,
}
impl Role {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Validator => "validator",
            Self::Sweep => "sweep agent",
        }
    }
}

pub(super) enum Evidence {
    Manual,
    Verdicts(HashSet<String>),
    Sweep(usize, Vec<Identity>),
}
pub(super) struct Agent<'a> {
    pub record: &'a Record,
    pub session: &'a str,
    pub id: &'a str,
    pub role: Role,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    worker_session: String,
    head: String,
    nonce: String,
    base: String,
    pr: String,
    #[serde(default, deserialize_with = "job_field")]
    sweep_agents: Option<usize>,
    #[serde(default, deserialize_with = "job_field")]
    sweep_index: Option<usize>,
}

fn job_field<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<usize>, D::Error> {
    usize::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct Description {
    id: String,
    #[serde(flatten)]
    identity: Identity,
}

impl Agent<'_> {
    pub(super) fn read(&self, candidate: Candidate, seen: &Coverage) -> Result<Evidence> {
        let text = candidate.text?;
        let Some(script) = &self.record.script else {
            return self.manual(candidate.source, &text);
        };
        let mut exchange = Exchange::parse(candidate.source, &text, self.id)?;
        let brief = exchange.brief.take().unwrap_or_default();
        let index = self.binding(script, &brief, seen)?;
        let answer = exchange.answer()?;
        let Some(job) = index else {
            return verdicts(script, &brief, answer, seen);
        };
        let keys = answer.findings.ok_or(Error::Answer)?;
        if !keys.is_empty() && self.record.findings == 0 {
            return Err(Error::UnexpectedFindings);
        }
        Ok(Evidence::Sweep(job, keys))
    }

    fn manual(&self, source: Source, text: &str) -> Result<Evidence> {
        let sha = self.record.head.as_str();
        let marker = |s: &str| s.contains("finalize-sweep validator") && s.contains(sha);
        let bound = |s: &str| {
            marker(s)
                && s.split('\n')
                    .any(|line| line == format!("session: {}", self.session))
        };
        let valid = match source {
            Source::Conversation => bound(text),
            Source::Codex => self
                .id
                .starts_with(&format!("/root/finalize_sweep_validator_{}", &sha[..12])),
            Source::Claude => marker(&messages::claude_brief(text)?),
            Source::Agy => messages::brain_brief(text, self.session, marker, bound)?,
        };
        if valid {
            Ok(Evidence::Manual)
        } else {
            Err(Error::Brief)
        }
    }

    fn binding(&self, script: &Script, brief: &str, seen: &Coverage) -> Result<Option<usize>> {
        let mut lines = brief.lines().skip(1);
        let head = self.record.head.as_str();
        let marker = format!("finalize-sweep {} {head}", self.role.name());
        if lines.next() != Some(marker.as_str()) {
            return Err(Error::Marker);
        }
        let raw = lines
            .next()
            .and_then(|s| s.strip_prefix("Sweep binding: "))
            .ok_or(Error::Binding("line is missing"))?;
        let binding: Binding =
            serde_json::from_str(raw).map_err(|e| Error::BindingJson(e.to_string()))?;
        for (actual, expected, reason) in [
            (
                binding.worker_session.as_str(),
                self.session,
                "worker_session differs",
            ),
            (&binding.head, head, "head differs"),
            (&binding.nonce, script.nonce.as_str(), "nonce differs"),
            (&binding.base, self.record.base.as_str(), "base differs"),
            (&binding.pr, script.pr.as_str(), "PR differs"),
        ] {
            if actual != expected {
                return Err(Error::Binding(reason));
            }
        }
        match self.role {
            Role::Validator if binding.sweep_agents.is_some() || binding.sweep_index.is_some() => {
                Err(Error::Binding("contains sweep job fields for a validator"))
            }
            Role::Validator => Ok(None),
            Role::Sweep => job_index(&binding, script, seen).map(Some),
        }
    }
}

fn job_index(binding: &Binding, script: &Script, seen: &Coverage) -> Result<usize> {
    if binding.sweep_agents != Some(script.agents.len()) {
        return Err(Error::JobCount);
    }
    let index = binding.sweep_index.ok_or(Error::JobIndex)?;
    if index >= script.agents.len() {
        return Err(Error::JobIndex);
    }
    if seen.jobs.contains(&index) {
        return Err(Error::RepeatedJob);
    }
    Ok(index)
}

fn verdicts(script: &Script, brief: &str, answer: Answer, seen: &Coverage) -> Result<Evidence> {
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
