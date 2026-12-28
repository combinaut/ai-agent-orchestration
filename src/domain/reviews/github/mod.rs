pub(crate) mod gate;
pub(crate) mod poll;
mod state;
mod trace;
pub(crate) mod write;
pub(crate) use state::{State, cooldown};
use std::{io, path::PathBuf};
use trace::Trace;

pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("usage: github-write [-h] [--timeout TIMEOUT] ...\ngithub-write: error: {0}")]
    Usage(String),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Message(String),
    #[error("{0}")]
    NoRepository(String),
    #[error("{0}")]
    Admission(String),
    #[error("GitHub poll deadline exceeded; state {0}")]
    Deadline(PathBuf),
    #[error("GitHub command interrupted")]
    Signal(u8),
    #[error("{source}")]
    Completed { source: Box<Error>, stdout: Vec<u8> },
}
impl Error {
    pub(crate) fn status(&self) -> u8 {
        match self {
            Self::Completed { source, .. } => source.status(),
            Self::Usage(_) => 2,
            Self::Signal(n) => 128 + n,
            _ => 1,
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Time {
    pub wall: f64,
    pub mono: f64,
}
impl Time {
    pub(crate) fn after(self, seconds: f64) -> Self {
        Self {
            wall: self.wall + seconds,
            mono: self.mono + seconds,
        }
    }
    pub(crate) fn left(self, now: Self) -> f64 {
        (self.wall - now.wall).min(self.mono - now.mono)
    }
}
pub(crate) struct Reply {
    pub code: u8,
    pub stdout: Vec<u8>,
    pub stderr: String,
    pub limited: bool,
}
impl Reply {
    pub(crate) fn check_repo(self, args: &[String]) -> Result<Self> {
        if self.code == 0 || !matches!(args,[a,b,..] if a=="repo" && b=="view") {
            return Ok(self);
        }
        let message = self.stderr.to_lowercase();
        if [
            "not a git repository",
            "none of the git remotes",
            "no git remotes found",
        ]
        .iter()
        .any(|s| message.contains(s))
        {
            return Err(Error::NoRepository(self.stderr));
        }
        Ok(self)
    }
    pub(crate) fn classify(&mut self, now: f64) -> Option<f64> {
        let trace = Trace::parse(&self.stderr);
        self.limited = trace.limited();
        let delay = trace.delay(now);
        if self.limited && self.code == 0 {
            self.code = 1;
        }
        self.stderr = trace.message;
        if self.code != 0 && self.stderr.is_empty() {
            self.stderr = format!("gh failed (exit {})", self.code);
        }
        delay
    }
}
pub(crate) struct Request<'a> {
    pub args: &'a [String],
    pub input: Option<&'a [u8]>,
    pub caller: &'static str,
    pub base: f64,
    pub jitter: f64,
    pub deadline: Time,
}
pub(crate) trait Gh {
    fn invoke(&self, request: &Request<'_>) -> Result<Reply>;
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod gated_tests;
