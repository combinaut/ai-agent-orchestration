mod binding;
mod verdicts;

use std::collections::HashSet;

use super::findings::Identity;
use super::manifest::Script;
use super::messages::{self, Exchange};
use super::{Candidate, Coverage, Error, Record, Result, Source, Transcripts, token};
use verdicts::verdicts;

#[derive(Clone, Copy)]
pub(super) enum Role {
    Validator,
    Sweep,
}
impl Role {
    fn name(self) -> &'static str {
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
    pub(super) record: &'a Record,
    pub(super) session: &'a str,
    pub(super) id: &'a str,
    pub(super) role: Role,
}

impl Agent<'_> {
    fn read(&self, candidate: Candidate, seen: &Coverage) -> Result<Evidence> {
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

    fn evidence(&self, candidate: Candidate, committed: i64, seen: &Coverage) -> Result<Evidence> {
        if candidate.modified < committed && candidate.text.is_ok() {
            return Err(Error::Stale);
        }
        self.read(candidate, seen)
    }

    pub(super) fn verify(
        &self,
        committed: i64,
        store: &impl Transcripts,
        seen: &Coverage,
    ) -> Result<Evidence> {
        let id = self.id;
        let session = self.session;
        let role = self.role;
        if !token(id)
            && !id
                .strip_prefix('/')
                .is_some_and(|p| p.split('/').all(token))
        {
            return Err(Error::AgentId);
        }
        let mut choices =
            store.candidates(session, id, self.record.script.as_ref().map(|s| s.runtime));
        choices.sort_by_key(|c| std::cmp::Reverse(c.modified));
        let mut failure = None;
        for candidate in choices {
            let result = self.evidence(candidate, committed, seen);
            match result {
                Ok(evidence) => return Ok(evidence),
                Err(error) => {
                    failure.get_or_insert(error);
                }
            }
        }
        Err(Error::Agent {
            role: role.name(),
            id: id.into(),
            reason: Box::new(failure.unwrap_or(Error::NoTranscript)),
        })
    }
}
