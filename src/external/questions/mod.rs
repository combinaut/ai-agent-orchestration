mod document;
mod finish;
pub(crate) use document::Document;
pub(crate) use finish::{FEED_ERROR, finish};
mod reminders;
pub(crate) use reminders::reopen;
mod launch;
mod process;
use crate::{
    domain::{
        agents,
        questions::{Panes, valid},
        settings::Values,
    },
    external::{
        agents::{Client, pane},
        settings,
    },
    paths::Paths,
};
use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("usage: ask-user-question <slug> <file> | close <slug> | hide <slug>")]
    Usage,
    #[error("invalid question slug: {0}")]
    Slug(String),
    #[error("question pane already open: {0}")]
    Duplicate(String),
    #[error("to-do pane not found")]
    Anchor,
    #[error("question is not a regular file: {0}")]
    NotFile(PathBuf),
    #[error("question file does not exist: {0}")]
    Missing(PathBuf),
    #[error("question file is empty: {0}")]
    Empty(PathBuf),
    #[error("question file must be {0}")]
    Canonical(PathBuf),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Agent(#[from] agents::Error),
    #[error(transparent)]
    Config(#[from] crate::SettingsError),
    #[error(transparent)]
    Home(#[from] crate::paths::MissingHome),
}
type Result<T> = std::result::Result<T, Error>;
impl Error {
    pub(crate) fn status(&self) -> u8 {
        const USAGE: u8 = 64;
        const INPUT: u8 = 66;
        const UNAVAILABLE: u8 = 69;
        const CREATE: u8 = 73;
        const TIMEOUT: u8 = 124;
        match self {
            Self::Usage | Self::Slug(_) => USAGE,
            Self::Missing(_) | Self::NotFile(_) | Self::Empty(_) | Self::Canonical(_) => INPUT,
            Self::Anchor => UNAVAILABLE,
            Self::Duplicate(_) => CREATE,
            Self::Io(e) | Self::Agent(agents::Error::Io(e)) => match e.kind() {
                io::ErrorKind::TimedOut | io::ErrorKind::Interrupted => TIMEOUT,
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => CREATE,
                _ => 1,
            },
            Self::Config(_) => crate::SettingsError::STATUS,
            _ => 1,
        }
    }
}
fn orch_executable() -> io::Result<PathBuf> {
    env::current_exe()?.canonicalize()
}
fn save(path: &Path, text: &str) -> io::Result<()> {
    let mut file = NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    writeln!(file, "{}", text.trim())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
fn lock_file(dir: &Path) -> io::Result<Option<File>> {
    if env::var_os("ORCH_ANSWERS_LOCK_HELD").is_some_and(|v| !v.is_empty()) {
        return Ok(None);
    }
    fs::create_dir_all(dir)?;
    let file = File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(dir.join(".answers.lock"))?;
    Ok(Some(file))
}
fn lock(dir: &Path) -> io::Result<Option<File>> {
    let guard = lock_file(dir)?;
    if let Some(file) = &guard {
        file.lock()?;
    }
    Ok(guard)
}
fn check_unread(path: &Path, slug: &str) -> io::Result<()> {
    let prefix = format!("{slug}.");
    for entry in fs::read_dir(path.parent().ok_or(io::ErrorKind::InvalidInput)?)? {
        let name = entry?.file_name();
        let text = name.to_string_lossy();
        if text.starts_with(&prefix)
            && (text.ends_with(".answer") || text.ends_with(".answer.processing"))
        {
            return Err(io::Error::other(format!(
                "{slug} has an unread answer. Retry after the answers watcher picks it up."
            )));
        }
    }
    Ok(())
}
fn cancel(path: &Path, slug: &str) -> io::Result<()> {
    for suffix in ["md", "remind", "asker-pane"] {
        remove(&path.with_extension(suffix))?;
    }
    clear_seen(path, slug)
}
fn clear_seen(path: &Path, slug: &str) -> io::Result<()> {
    let prefix = format!("{slug}.");
    for entry in fs::read_dir(path.parent().ok_or(io::ErrorKind::InvalidInput)?)? {
        let entry = entry?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text.starts_with(&prefix) && text.ends_with(".answer.seen") {
            remove(&entry.path())?;
        }
    }
    Ok(())
}
pub(crate) fn directory(values: &Values, paths: &Paths) -> PathBuf {
    match values["ORCH_USER_QUESTIONS_DIR"].as_str() {
        "" => paths.claude.root().join("coordinator/questions"),
        path => path.into(),
    }
}

pub(crate) fn ask(args: &[String]) -> Result<()> {
    let [first, second] = args else {
        return Err(Error::Usage);
    };
    let input = Path::new(second);
    let close = first == "close";
    let hide = first == "hide" && (valid(second) || !input.is_file());
    let slug = if close || hide { second } else { first };
    if !valid(slug) {
        return Err(Error::Slug(slug.clone()));
    }
    let values = settings::values()?;
    let paths = Paths::from_env()?;
    let dir = directory(&values, &paths);
    let _lock = lock(&dir)?;
    let question = dir.canonicalize()?.join(format!("{slug}.md"));
    let duration = Duration::from_secs(if close || hide { 30 } else { 60 });
    let session = launch::Session::new(&values, paths.claude.home(), Instant::now() + duration)?;
    if close {
        check_unread(&question, slug)?;
    }
    if close || hide {
        session.close(slug)?;
        if close {
            cancel(&question, slug)?;
        }
        return Ok(());
    }
    let caller = env::var("HERDR_PANE_ID").unwrap_or_default();
    session.open(&question, slug, input, &caller)?;
    clear_seen(&question, slug)?;
    Ok(())
}
