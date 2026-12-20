mod agy;
mod error;
mod messages;
mod plan;
mod record;
mod transcript;

use record::Identity;
pub(crate) use record::{Record, Runtime, Sha};
use std::collections::HashSet;
use transcript::{Agent, Evidence, Role};

pub(crate) use error::Error;

pub(crate) type Result<T> = std::result::Result<T, Error>;

pub(crate) trait History {
    fn resolve(&self, sha: &Sha) -> Result<()>;
    fn ancestor(&self, from: &Sha, to: &Sha) -> Result<bool>;
    fn log(&self, from: &Sha, to: &Sha) -> Result<String>;
    fn timestamp(&self, sha: &Sha) -> Result<i64>;
}

#[derive(Clone, Copy)]
pub(crate) enum Source {
    Claude,
    Codex,
    Agy,
    Conversation,
}
pub(crate) struct Candidate {
    pub(crate) source: Source,
    pub(crate) modified: i64,
    pub(crate) text: Result<String>,
}

pub(crate) trait Transcripts {
    fn candidates(&self, session: &str, id: &str, runtime: Option<Runtime>) -> Vec<Candidate>;
}

pub(crate) fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

#[derive(Default)]
struct Coverage {
    validated: HashSet<String>,
    jobs: HashSet<usize>,
    found: HashSet<Identity>,
}

pub(crate) struct Request<'a> {
    pub(crate) head: &'a Sha,
    pub(crate) base: Option<&'a Sha>,
    pub(crate) exact: bool,
    pub(crate) session: Option<&'a str>,
    pub(crate) no_transcripts: bool,
}

pub(crate) struct Proof {
    pub(crate) commits: String,
    pub(crate) attestation: bool,
}

impl Record {
    pub(crate) fn check(
        &self,
        request: &Request<'_>,
        git: &impl History,
        store: &impl Transcripts,
    ) -> Result<Proof> {
        self.check_history(request, git)?;
        let commits = git.log(&self.head, request.head)?;
        if !request.no_transcripts && (self.script.is_some() || !self.validators.is_empty()) {
            let session = request.session.filter(|s| token(s)).ok_or(Error::Session)?;
            self.verify(session, git.timestamp(&self.head)?, store)?;
        }
        Ok(Proof {
            commits,
            attestation: request.no_transcripts && (self.script.is_some() || self.findings > 0),
        })
    }

    fn check_history(&self, request: &Request<'_>, git: &impl History) -> Result<()> {
        if let Some(base) = request.base
            && base != &self.base
        {
            return Err(Error::BaseMismatch(
                self.base.as_str().into(),
                base.as_str().into(),
            ));
        }
        if request.exact && request.head != &self.head {
            return Err(Error::Exact);
        }
        git.resolve(&self.base)?;
        git.resolve(&self.head)?;
        if request.head != &self.head {
            git.resolve(request.head)?;
        }
        if !git.ancestor(&self.base, &self.head)? {
            return Err(Error::BaseAncestry);
        }
        if !git.ancestor(&self.head, request.head)? {
            return Err(Error::HeadAncestry);
        }
        Ok(())
    }
    fn verify_validators(
        &self,
        session: &str,
        committed: i64,
        store: &impl Transcripts,
        coverage: &mut Coverage,
    ) -> Result<()> {
        for id in &self.validators {
            let agent = Agent {
                record: self,
                session,
                id,
                role: Role::Validator,
            };
            if let Evidence::Verdicts(ids) = agent.verify(committed, store, coverage)? {
                coverage.validated.extend(ids);
            }
        }
        Ok(())
    }
    fn verify(&self, session: &str, committed: i64, store: &impl Transcripts) -> Result<()> {
        let mut coverage = Coverage::default();
        self.verify_validators(session, committed, store, &mut coverage)?;
        let Some(script) = &self.script else {
            return Ok(());
        };
        if coverage.validated.len() != self.findings {
            return Err(Error::Unjudged);
        }
        for id in &script.agents {
            let agent = Agent {
                record: self,
                session,
                id,
                role: Role::Sweep,
            };
            if let Evidence::Sweep(index, keys) = agent.verify(committed, store, &coverage)? {
                coverage.jobs.insert(index);
                coverage.found.extend(keys);
            }
        }
        if coverage.found.len() != self.findings
            || script
                .entries
                .values()
                .any(|(key, _)| !coverage.found.contains(key))
        {
            return Err(Error::SweepMismatch);
        }
        Ok(())
    }
}

impl Agent<'_> {
    fn evidence(&self, candidate: Candidate, committed: i64, seen: &Coverage) -> Result<Evidence> {
        if candidate.modified < committed && candidate.text.is_ok() {
            return Err(Error::Stale);
        }
        self.read(candidate, seen)
    }

    fn verify(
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

#[cfg(test)]
mod tests;
