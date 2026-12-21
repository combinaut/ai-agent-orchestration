mod answers;
mod context;
mod event;
mod hog;
mod inbox;
mod pressure;
mod reviews;
mod runner;
mod workers;
use crate::{
    external::watch::{self, Store},
    paths::Paths,
};
use clap::ValueEnum;
pub(crate) use event::{Alert, State};
pub(crate) use runner::run;
use std::{io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Mode {
    Prs,
    Audit,
    Pulls,
    Context,
    Workers,
    Hog,
    Balance,
    Host,
    Answers,
    #[value(alias = "notify-inbox", alias = "inbox-context")]
    Inbox,
    Feed,
}
impl Mode {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Balance => "balance",
            Self::Hog => "hog",
            Self::Workers => "workers",
            Self::Context => "context",
            Self::Answers => "answers",
            Self::Inbox => "inbox",
            Self::Pulls => "pulls",
            Self::Audit => "audit",
            Self::Prs => "prs",
            Self::Feed => "feed",
        }
    }
    fn timing(self) -> (u64, u64) {
        match self {
            Self::Balance => (60, 300),
            Self::Hog => (5, 120),
            Self::Host | Self::Workers | Self::Answers => (60, 120),
            Self::Context => (300, 120),
            Self::Inbox => (5, 60),
            Self::Pulls => (150, 600),
            Self::Audit => (1800, 1800),
            Self::Prs => (60, 600),
            Self::Feed => (1, 5),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Sql(#[from] rusqlite::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("scan failed (exit {0})")]
    Child(u8),
}
impl Error {
    pub(crate) fn status(&self) -> u8 {
        match self {
            Self::Io(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                73
            }
            Self::Child(code) => *code,
            _ => 1,
        }
    }
}
pub(crate) type Result<T> = std::result::Result<T, Error>;

pub(crate) fn pass(mode: Mode, dir: &Path, paths: &Paths) -> Result<()> {
    let now = jiff::Timestamp::now().as_second();
    let mut db = Store::open(dir)?;
    let old = db.load(mode, now)?;
    match mode {
        Mode::Host | Mode::Balance => pressure::scan(mode, &mut db, &old, now),
        Mode::Hog => hog::scan(&mut db, &old, now),
        Mode::Workers => workers::scan(&mut db, &old, paths, now),
        Mode::Context => context::scan(&mut db, &old, paths, now),
        Mode::Answers => answers::scan(&mut db, &old, paths, now),
        Mode::Inbox => inbox::deliver(&db, paths, now),
        Mode::Prs | Mode::Audit | Mode::Pulls => reviews::scan(mode, &mut db, &old, paths, now),
        Mode::Feed => inbox::follow(&db, now),
    }
}
fn values() -> Result<crate::domain::settings::Values> {
    crate::external::settings::values().map_err(|e| Error::Invalid(e.to_string()))
}
