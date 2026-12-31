mod answers;
mod context;
mod event;
mod feed;
mod focus;
mod hog;
mod inbox;
mod pressure;
mod quota;
#[cfg(feature = "remote")]
pub(crate) mod remote;
mod reviews;
mod runner;
mod todo;
mod usage;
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
    Cycle,
    Update,
    Check,
    Usage,
    Focus,
    Todo,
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
            Self::Update => "update",
            Self::Balance => "balance",
            Self::Hog => "hog",
            Self::Workers => "workers",
            Self::Context => "context",
            Self::Answers => "answers",
            Self::Inbox => "inbox",
            Self::Pulls => "pulls",
            Self::Audit => "audit",
            Self::Prs => "prs",
            Self::Todo => "todo",
            Self::Focus => "focus",
            Self::Usage => "usage",
            Self::Cycle => "cycle",
            Self::Check => "check",
            Self::Feed => "feed",
        }
    }
    fn timing(self) -> (u64, u64) {
        match self {
            Self::Balance => (60, 300),
            Self::Hog => (5, 120),
            Self::Todo | Self::Host | Self::Workers | Self::Answers => (60, 120),
            Self::Context => (300, 120),
            Self::Inbox => (5, 60),
            Self::Pulls => (150, 600),
            Self::Audit => (1800, 1800),
            Self::Prs => (60, 600),
            Self::Focus | Self::Update => (900, 120),
            Self::Usage => (60, 30),
            Self::Cycle | Self::Check => (60, 1800),
            Self::Feed => (10, 5),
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
    #[error("No Coordinator is bound. Inbox delivery will retry.")]
    UnboundCoordinator,
    #[error("database is locked")]
    ScanBusy,
}
pub(crate) const SCAN_BUSY_EXIT: u8 = 75;

impl Error {
    pub(crate) fn database_busy(&self) -> bool {
        use rusqlite::ErrorCode::{DatabaseBusy, DatabaseLocked};
        match self {
            Self::Sql(rusqlite::Error::SqliteFailure(error, _)) => {
                matches!(error.code, DatabaseBusy | DatabaseLocked)
            }
            Self::ScanBusy => true,
            _ => false,
        }
    }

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
    let _pass = watch::lock(dir, &format!("{}.pass", mode.name()))?;
    let mut db = Store::open(dir)?;
    let old = db.load(mode, now)?;
    match mode {
        Mode::Host | Mode::Balance => pressure::scan(mode, &mut db, &old, now),
        Mode::Hog => hog::scan(&mut db, &old, now),
        Mode::Workers => workers::scan(&mut db, &old, paths, now),
        Mode::Context => context::scan(&mut db, &old, paths, now),
        Mode::Answers => {
            answers::scan(&mut db, &old, paths, now)?;
            if !db.preview
                && let Err(e) = quota::poll(paths)
            {
                eprintln!("quota popup: {e}");
            }
            Ok(())
        }
        Mode::Inbox => inbox::scan(&mut db, paths, now),
        Mode::Prs | Mode::Audit | Mode::Pulls => reviews::scan(mode, &mut db, &old, paths, now),
        Mode::Todo => todo::scan(&mut db, &old, paths, now),
        Mode::Focus => focus::scan(paths),
        Mode::Update => Ok(crate::external::update::state::watch()?),
        Mode::Usage => usage::scan(paths),
        Mode::Cycle | Mode::Check => Err(Error::Invalid("batch requires supervisor".into())),
        Mode::Feed => inbox::follow(&db),
    }
}
pub(crate) fn values() -> Result<crate::domain::settings::Values> {
    crate::external::settings::values().map_err(|e| Error::Invalid(e.to_string()))
}

pub(crate) fn slot_dir(paths: &Paths, cfg: &crate::domain::settings::Values) -> std::path::PathBuf {
    match cfg.get("ORCH_HEAVY_SLOTS_DIR").map_or("", String::as_str) {
        "" => paths.slot_dir(),
        dir => dir.into(),
    }
}

fn status_files(id: &str, name: &str) -> impl Iterator<Item = String> {
    crate::external::status_file::filename(id)
        .into_iter()
        .chain([
            format!(
                "{}.md",
                crate::domain::agents::name_format::NameFormat::default().show(name)
            ),
            format!("{name}.md"),
        ])
}
