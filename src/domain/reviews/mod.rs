mod agy;
mod record;
mod transcript;

use std::collections::HashSet;
use std::process::ExitCode;

use record::Identity;
pub(crate) use record::{Record, Runtime, Sha};
use transcript::{Evidence, Role};

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("cannot read: {0}")]
    Io(#[from] std::io::Error),
    #[error("{role} {id}: {reason}")]
    Agent {
        role: &'static str,
        id: String,
        reason: String,
    },
}

impl Error {
    pub(crate) fn exit_code(&self) -> ExitCode {
        match self {
            Self::Invalid(_) | Self::Json(_) | Self::Io(_) | Self::Agent { .. } => {
                ExitCode::FAILURE
            }
        }
    }
}

impl From<&str> for Error {
    fn from(reason: &str) -> Self {
        Self::Invalid(reason.into())
    }
}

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
        if let Some(base) = request.base
            && base != &self.base
        {
            return Err(Error::Invalid(format!(
                "base {}, expected {}",
                self.base.as_str(),
                base.as_str()
            )));
        }
        if request.exact && request.head != &self.head {
            return Err("swept commit differs from exact head".into());
        }
        git.resolve(&self.base)?;
        git.resolve(&self.head)?;
        if request.head != &self.head {
            git.resolve(request.head)?;
        }
        if !git.ancestor(&self.base, &self.head)? {
            return Err(Error::Invalid(format!(
                "base {} is not an ancestor of the swept {}",
                self.base.as_str(),
                self.head.as_str()
            )));
        }
        if !git.ancestor(&self.head, request.head)? {
            return Err("swept commit is not an ancestor of the PR head".into());
        }
        let commits = git.log(&self.head, request.head)?;
        if !request.no_transcripts && (self.script.is_some() || !self.validators.is_empty()) {
            let session = request
                .session
                .filter(|s| token(s))
                .ok_or("--session <worker session id> is required")?;
            self.verify(session, git.timestamp(&self.head)?, store)?;
        }
        Ok(Proof {
            commits,
            attestation: request.no_transcripts && (self.script.is_some() || self.findings > 0),
        })
    }

    fn verify(&self, session: &str, committed: i64, store: &impl Transcripts) -> Result<()> {
        let mut coverage = Coverage::default();
        let verify = |role: Role, id: &str, seen: &Coverage| {
            let agent = transcript::Agent {
                record: self,
                session,
                id,
                role,
            };
            if !token(id)
                && !id
                    .strip_prefix('/')
                    .is_some_and(|p| p.split('/').all(token))
            {
                return Err("agent id is not a plain id".into());
            }
            let mut choices =
                store.candidates(session, id, self.script.as_ref().map(|s| s.runtime));
            choices.sort_by_key(|c| std::cmp::Reverse(c.modified));
            let mut failure = None;
            for candidate in choices {
                let result = if candidate.modified < committed {
                    Err("was written before commit".into())
                } else {
                    agent.read(candidate, seen)
                };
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
                reason: failure.map_or_else(
                    || format!("no supported transcript of session {session}"),
                    |e| e.to_string(),
                ),
            })
        };
        for id in &self.validators {
            if let Evidence::Verdicts(ids) = verify(Role::Validator, id, &coverage)? {
                coverage.validated.extend(ids);
            }
        }
        if let Some(script) = &self.script {
            if coverage.validated.len() != self.findings {
                return Err("transcript verdict ids do not cover every record finding".into());
            }
            for id in &script.agents {
                if let Evidence::Sweep(index, keys) = verify(Role::Sweep, id, &coverage)? {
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
                return Err("sweep transcript findings do not match record findings".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
