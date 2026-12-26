use super::{
    Duration, Instant, Path, Paths, Result, cancel, document::Document, io, launch::Session, lock,
    remove, save, settings, valid,
};
use crate::external::agents::lock::shared;
use jiff::ZonedDateTime;
use std::{fs::File, io::Write, os::unix::fs::OpenOptionsExt, process::ExitCode};

pub(crate) const FEED_ERROR: u8 = 74;
fn check_feed(root: &Path) -> io::Result<()> {
    let dir = root.join("coordinator/watchers/prod-context");
    let _guard = shared(&dir.join("coordinator-feed.lock"))?;
    File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(dir.join("coordinator-feed.log"))?;
    Ok(())
}

fn record(root: &Path, line: &str) -> io::Result<()> {
    let dir = root.join("coordinator/watchers/prod-context");
    let _guard = shared(&dir.join("coordinator-feed.lock"))?;
    let now = ZonedDateTime::now();
    let stamp = now.strftime("%FT%T%z");
    let row = format!("{stamp} answers: {line} (start)\n");
    File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(dir.join("coordinator-feed.log"))?
        .write_all(row.as_bytes())
}

pub(crate) fn finish(path: &Path, digest: &str, when: Option<jiff::Timestamp>) -> ExitCode {
    let deadline = when.map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()));
    match apply(path, digest, deadline.as_ref()) {
        Ok(code) => code,
        Err(err) => ExitCode::from(err.status()),
    }
}
fn apply(path: &Path, digest: &str, when: Option<&ZonedDateTime>) -> Result<ExitCode> {
    rustix::process::setsid().map_err(io::Error::from)?;
    let slug = question_slug(path)?;
    let paths = Paths::from_env()?;
    let values = settings::values()?;
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let _guard = lock(dir)?;
    Document::check(path, digest)?;
    if when.is_none() {
        super::check_unread(path, slug)?;
    }
    if check_feed(paths.claude.root()).is_err() {
        return Ok(ExitCode::from(FEED_ERROR));
    }
    Session::new(
        &values,
        paths.claude.home(),
        Instant::now() + Duration::from_secs(30),
    )
    .and_then(|session| session.close(slug))?;
    let reminder = path.with_extension("remind");
    let line = message(&reminder, slug, when)?;
    if record(paths.claude.root(), &line).is_err() {
        if when.is_some() {
            remove(&reminder)?;
        }
        return Ok(ExitCode::from(FEED_ERROR));
    }
    if when.is_none() {
        cancel(path, slug)?;
    }
    Ok(ExitCode::SUCCESS)
}
fn question_slug(path: &Path) -> io::Result<&str> {
    if path.extension().is_none_or(|ext| ext != "md") {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| valid(s))
        .ok_or_else(|| io::ErrorKind::InvalidInput.into())
}
fn message(reminder: &Path, slug: &str, when: Option<&ZonedDateTime>) -> io::Result<String> {
    let Some(time) = when else {
        return Ok(format!("DISMISSED {slug}"));
    };
    let stamp = time.timestamp();
    save(
        reminder,
        &format!("{}.{:09}", stamp.as_second(), stamp.subsec_nanosecond()),
    )?;
    Ok(format!("REMIND {slug} {}", time.strftime("%F %H:%M")))
}
