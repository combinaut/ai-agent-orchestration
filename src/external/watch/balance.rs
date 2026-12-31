mod cpu;
use super::{
    Error, Path, Result, files,
    machine::{Metrics, output},
    read,
};
use rustix::process::{Pid, getuid, test_kill_process};
use std::collections::BTreeMap;

pub(crate) fn slots(dir: &Path) -> Result<u32> {
    u32::try_from(live(dir)?.len()).map_err(|e| Error::Invalid(e.to_string()))
}
pub(crate) fn live(dir: &Path) -> Result<Vec<String>> {
    let mut count = vec![];
    for path in files(dir)? {
        if path
            .file_name()
            .is_none_or(|s| s.to_string_lossy().starts_with('.'))
            || !path.is_file()
        {
            continue;
        }
        let text = read(&path, 65536)?;
        if live_pid(&text)? {
            count.push(
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    Ok(count)
}
fn worktree(cwd: &Path) -> Option<&Path> {
    cwd.ancestors()
        .find(|p| p.join(".git").exists() && p.components().any(|c| c.as_os_str() == "worktrees"))
        .or_else(|| {
            cwd.ancestors()
                .find(|p| p.parent().is_some_and(|d| d.ends_with("worktrees")))
        })
}
fn directories() -> Result<BTreeMap<String, String>> {
    let mut dirs = BTreeMap::new();
    if !cfg!(target_os = "macos") {
        return Ok(dirs);
    }
    let data = output(
        "lsof",
        &[
            "-a",
            "-u",
            &getuid().as_raw().to_string(),
            "-d",
            "cwd",
            "-Fn",
        ],
    )?;
    let mut pid = "";
    for line in data.lines() {
        if let Some(value) = line.strip_prefix('p') {
            pid = value;
            continue;
        }
        if let Some(value) = line.strip_prefix('n') {
            dirs.insert(pid.into(), value.into());
        }
    }
    Ok(dirs)
}
fn stats(
    line: &str,
    dirs: &BTreeMap<String, String>,
    sample: &mut cpu::Sample,
    old: &BTreeMap<String, i64>,
) -> Option<(String, f64, f64)> {
    let mut cols = line.split_whitespace();
    let pid = cols.next()?;
    let cpu = cols.next()?.parse().ok()?;
    let rss = cols.next()?.parse::<f64>().ok()?;
    let cwd = if cfg!(target_os = "macos") {
        dirs.get(pid)?.into()
    } else {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?
    };
    let root = worktree(&cwd)?;
    let cpu = if cfg!(target_os = "macos") {
        cpu
    } else {
        sample.measure(pid, old)?
    };
    Some((root.to_string_lossy().into_owned(), cpu, rss / 1024.))
}
pub(crate) fn trees(
    metrics: &mut Metrics,
    old: &BTreeMap<String, i64>,
) -> Result<(String, BTreeMap<String, i64>)> {
    let mut sample =
        cpu::Sample::new().ok_or_else(|| Error::Invalid("CPU clock unavailable".into()))?;
    let dirs = directories()?;
    let data = output(
        "ps",
        &[
            "-U",
            &getuid().as_raw().to_string(),
            "-o",
            "pid=,pcpu=,rss=",
        ],
    )?;
    let mut totals = BTreeMap::new();
    for (name, cpu, mb) in data
        .lines()
        .filter_map(|line| stats(line, &dirs, &mut sample, old))
    {
        let entry = totals.entry(name).or_insert((0., 0.));
        entry.0 += cpu;
        entry.1 += mb;
    }
    let count = totals.values().filter(|(cpu, _)| *cpu >= 80.).count();
    metrics.insert("heavy", u32::try_from(count).ok().map(f64::from));
    Ok((top(totals), sample.ticks))
}
fn top(totals: BTreeMap<String, (f64, f64)>) -> String {
    let mut rows = totals.into_iter().collect::<Vec<_>>();
    rows.sort_by(|(_, a), (_, b)| b.0.total_cmp(&a.0));
    let mut names = BTreeMap::new();
    for (path, _) in &rows {
        *names.entry(Path::new(path).file_name()).or_insert(0) += 1;
    }
    rows.iter()
        .take(4)
        .map(|(name, (cpu, mb))| {
            let base = Path::new(name).file_name();
            let label = if names[&base] == 1 {
                base.and_then(|s| s.to_str()).unwrap_or(name)
            } else {
                name
            };
            format!("{label}({cpu:.0}%,{mb:.0}MB)")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn live_pid(text: &str) -> Result<bool> {
    let pid = text
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<i32>().ok())
        .filter(|p| *p > 0)
        .and_then(Pid::from_raw)
        .ok_or_else(|| Error::Invalid("invalid slot pid".into()))?;
    Ok(test_kill_process(pid) != Err(rustix::io::Errno::SRCH))
}
