use super::{Error, Layout, Path, check_parent, conflict, fs, journal, paths, symlink};
use rustix::fs::{CWD, RenameFlags, renameat_with};

pub(in crate::external::setup) fn pair(layout: &Layout, old: &Path, dest: &Path) -> bool {
    paths::runtime(layout, old, dest) && !dest.is_symlink() && dest.is_file()
}

pub(super) fn cache(layout: &Layout, old: &Path, dest: &Path) -> Result<(), Error> {
    fs::create_dir_all(super::parent(dest)?)?;
    journal::alias(layout, old, dest)?;
    if !dest.try_exists()? {
        fs::hard_link(old, dest)?;
    }
    let temp = tempfile::tempdir_in(super::parent(old)?)?;
    let alias = temp.path().join("cache");
    symlink(dest, &alias)?;
    fs::rename(alias, old)?;
    Ok(())
}

fn exchange(a: &Path, b: &Path) -> Result<(), Error> {
    renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE)
        .map_err(|e| Error::Read(a.into(), e.into()))
}

fn append(old: &Path, dest: &Path, backup: &Path, archive: tempfile::TempDir) -> Result<(), Error> {
    use std::os::unix::fs::MetadataExt;
    let mut target = fs::OpenOptions::new().append(true).open(dest)?;
    exchange(old, backup)?;
    let _ = archive.keep();
    let mut source = fs::File::open(backup)?;
    let (a, b) = (source.metadata()?, target.metadata()?);
    if a.dev() != b.dev() || a.ino() != b.ino() {
        std::io::copy(&mut source, &mut target)?;
    }
    Ok(())
}

pub(super) fn merge(layout: &Layout, old: &Path, dest: &Path, backup: &Path) -> Result<(), Error> {
    let name = old.file_name().ok_or_else(|| conflict(old))?;
    let group = if super::aliases::optional(layout, dest) {
        "runtime"
    } else {
        "sidebar"
    };
    let dir = backup.join(group);
    check_parent(layout, &dir.join(name))?;
    fs::create_dir_all(&dir)?;
    let archive = tempfile::Builder::new()
        .prefix(&format!("{group}-"))
        .tempdir_in(dir)?;
    let backup = archive.path().join(name);
    symlink(dest, &backup)?;
    journal::alias(layout, old, dest)?;
    if dest.ends_with("logs/guard/guard-bash.log")
        || dest.ends_with("logs/pr-tabs/host.log")
        || dest.ends_with("logs/pr-tabs/host.log.1")
        || dest.ends_with("state/usage/usage-ledger.tsv")
    {
        return append(old, dest, &backup, archive);
    }
    if old.metadata()?.modified()? > dest.metadata()?.modified()? {
        exchange(old, dest)?;
    }
    exchange(old, &backup)?;
    let _ = archive.keep();
    Ok(())
}

pub(in crate::external::setup) fn displaced(
    l: &Layout,
    dest: &Path,
    backup: &Path,
) -> Result<std::path::PathBuf, Error> {
    Ok(backup
        .join("displaced")
        .join(dest.strip_prefix(&l.orch).map_err(|_| conflict(dest))?))
}

pub(super) fn compatible(l: &Layout, old: &Path, dest: &Path) -> Result<bool, Error> {
    if pair(l, old, dest) {
        return Ok(true);
    }
    if dest.is_dir() && old.is_dir() && fs::read_dir(dest)?.next().is_none() {
        return Ok(true);
    }
    if old.is_file() && dest.is_file() && fs::read(old)? == fs::read(dest)? {
        return Ok(true);
    }
    if dest == l.orch.join("state/slots") {
        return Ok(false);
    }
    let config = l.claude().join("orchestration.toml");
    let links = l.claude().join(".orch-links");
    Ok(!super::complete(&l.orch)?
        && [config, links]
            .iter()
            .any(|p| p.is_file() && (!p.is_symlink() || journal::recorded(l, p).unwrap_or(false)))
        && (old.is_file() && dest.is_file() || old.is_dir() && dest.is_dir()))
}
