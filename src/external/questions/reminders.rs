use super::{Duration, Error, Instant, Path, PathBuf, Values, fs, io, launch::Session, remove};
use std::{collections::BTreeSet, os::unix::fs::MetadataExt, time::SystemTime};

const BUDGET: Duration = Duration::from_secs(20);
const OPEN: Duration = Duration::from_secs(10);
const MAX_REMINDER_BYTES: u64 = 1024;

type Snapshot = (u64, u64, String);

fn snapshot(path: &Path, info: &fs::Metadata) -> io::Result<Option<Snapshot>> {
    if !info.is_file() || info.len() > MAX_REMINDER_BYTES {
        return Ok(None);
    }
    Ok(Some((info.dev(), info.ino(), fs::read_to_string(path)?)))
}
fn remove_invalid(path: &Path, info: &fs::Metadata) -> io::Result<()> {
    if info.is_dir() {
        fs::remove_dir(path)
    } else {
        remove(path)
    }
}
fn attempt(
    path: &Path,
    now: f64,
    end: Instant,
    open: &impl Fn(&Path, &str, Instant) -> bool,
) -> io::Result<()> {
    let info = path.symlink_metadata()?;
    let Some(before) = snapshot(path, &info)? else {
        return remove_invalid(path, &info);
    };
    let question = path.with_extension("md");
    let Ok(until) = before.2.trim().parse::<f64>() else {
        return remove(path);
    };
    if !question.try_exists()? || !question.is_file() {
        return remove(path);
    }
    let Some(slug) = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| super::valid(s))
    else {
        return Ok(());
    };
    let start = Instant::now();
    if until > now || !until.is_finite() || start >= end {
        return Ok(());
    }
    let opened = open(&question, slug, end.min(start + OPEN));
    settle(path, &before, opened)
}
fn settle(path: &Path, before: &Snapshot, opened: bool) -> io::Result<()> {
    if snapshot(path, &path.symlink_metadata()?)?.as_ref() != Some(before) {
        return Ok(());
    }
    if opened {
        return remove(path);
    }
    fs::File::open(path)?.set_modified(SystemTime::now())
}
fn unanswered(paths: &[PathBuf]) -> Vec<&Path> {
    let answered = paths
        .iter()
        .filter_map(|p| {
            let (slug, suffix) = p.file_name()?.to_str()?.split_once('.')?;
            (matches!(suffix, "answer" | "remind")
                || suffix.ends_with("answer.seen")
                || suffix.ends_with("answer.processing"))
            .then_some(slug)
        })
        .collect::<BTreeSet<_>>();
    paths
        .iter()
        .map(PathBuf::as_path)
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "md")
                && path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|slug| super::valid(slug) && !answered.contains(slug))
                && path.with_extension("live").is_file()
                && super::Document::acquire(path).is_ok()
        })
        .collect()
}

fn restore(
    paths: &mut Vec<PathBuf>,
    values: &Values,
    home: &Path,
    end: Instant,
) -> super::Result<()> {
    if Instant::now() >= end {
        return Ok(());
    }
    let candidates = unanswered(paths);
    if candidates.is_empty() {
        return Ok(());
    }
    let rows = Session::new(values, home, end.min(Instant::now() + OPEN))?.list()?;
    let panes = super::Panes(&rows);
    let mut due = Vec::new();
    for path in candidates {
        let slug = path.file_stem().unwrap_or_default().to_string_lossy();
        if panes.exact(&format!("Q: {slug}")).is_none() || Instant::now() >= end {
            continue;
        }
        let marker = path.with_extension("remind");
        super::save(&marker, "0")?;
        due.push(marker);
    }
    paths.extend(due);
    Ok(())
}

pub(crate) fn reopen(mut paths: Vec<PathBuf>, now: f64, values: &Values, home: &Path) {
    let end = Instant::now() + BUDGET;
    if let Err(e) = restore(&mut paths, values, home, end) {
        eprintln!("cannot restore questions: {e}");
    }
    paths.retain(|p| p.extension().is_some_and(|e| e == "remind"));
    paths.sort_by_cached_key(|p| p.symlink_metadata().and_then(|m| m.modified()).ok());
    let open = |path: &Path, slug: &str, deadline| {
        let caller = match fs::read_to_string(path.with_extension("asker-pane")) {
            Ok(id) => id,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                eprintln!("cannot read asker for {slug}: {e}");
                return false;
            }
        };
        let result = Session::new(values, home, deadline)
            .and_then(|s| s.open(path, slug, path, caller.trim()));
        match result {
            Ok(()) | Err(Error::Duplicate(_)) => true,
            Err(e) => {
                eprintln!("cannot reopen {slug}: {e}");
                false
            }
        }
    };
    for path in paths {
        if let Err(e) = attempt(&path, now, end, &open) {
            eprintln!("{}: {e}", path.display());
        }
    }
}

#[test]
fn replacement_and_budget() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("q.remind");
    fs::write(path.with_extension("md"), "why").unwrap();
    fs::write(&path, "1").unwrap();
    attempt(&path, 2., Instant::now(), &|_, _, _| panic!()).unwrap();
    attempt(&path, 2., Instant::now() + OPEN, &|_, _, _| {
        super::save(&path, "1").unwrap();
        true
    })
    .unwrap();
    assert!(path.exists());
}

#[test]
fn expired_budget_retains_three_hundred_due_questions() {
    let dir = tempfile::tempdir().unwrap();
    let end = Instant::now();
    let mut shells = Vec::new();
    for i in 0..300 {
        let path = dir.path().join(format!("q-{i}.remind"));
        fs::write(path.with_extension("md"), "question").unwrap();
        fs::write(path.with_extension("live"), "").unwrap();
        shells.push(path.with_extension("md"));
        fs::write(&path, "0").unwrap();
        attempt(&path, 1., end, &|_, _, _| panic!("opener after budget")).unwrap();
        assert!(path.exists());
        remove(&path).unwrap();
    }
    restore(&mut shells, &Values::new(), dir.path(), end).unwrap();
    assert_eq!(shells.len(), 300);
}
