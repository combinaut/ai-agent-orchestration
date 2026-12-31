use super::{Duration, Error, Path, Result, read};
use std::collections::BTreeMap;
use subprocess::{Exec, Redirection};

pub(crate) fn output(cmd: &str, args: &[&str]) -> Result<String> {
    timed(cmd, args, Duration::from_secs(10))
}
pub(crate) fn timed(cmd: &str, args: &[&str], timeout: Duration) -> Result<String> {
    const MAX: usize = 8 * 1024 * 1024;
    let mut job = Exec::cmd(cmd)
        .args(args.iter().copied())
        .stdout(Redirection::Pipe)
        .start()?;
    let result = job
        .communicate()?
        .limit_time(timeout)
        .limit_size(MAX)
        .read();
    if result.is_err() || result.as_ref().is_ok_and(|(s, _)| s.len() >= MAX) {
        let _ = job.kill();
        return Err(Error::Invalid(format!("{cmd}: timed out or oversized")));
    }
    let Some(status) = job.wait_timeout(Duration::from_secs(1))? else {
        let _ = job.kill();
        return Err(Error::Invalid(format!("{cmd}: timeout")));
    };
    if !status.success() {
        return Err(Error::Invalid(format!("{cmd}: {status}")));
    }
    Ok(String::from_utf8_lossy(&result?.0).into_owned())
}

pub(crate) type Metrics = BTreeMap<&'static str, Option<f64>>;
pub(crate) fn host() -> Metrics {
    readings(Duration::from_secs(10), false)
}
#[cfg(feature = "remote")]
pub(crate) fn host_within(timeout: Duration) -> Metrics {
    readings(timeout, true)
}
fn readings(timeout: Duration, strict: bool) -> Metrics {
    let mut values = if cfg!(target_os = "macos") {
        mac(timeout)
    } else {
        linux()
    };
    let count = timed("ps", &["-A", "-o", "pid="], timeout)
        .ok()
        .filter(|s| !strict || valid_processes(s))
        .and_then(|s| u32::try_from(s.lines().count()).ok());
    values.insert("procs", count.map(f64::from));
    values
}
fn valid_processes(s: &str) -> bool {
    s.ends_with('\n') && s.lines().all(|line| line.trim().parse::<u32>().is_ok())
}
fn mac(timeout: Duration) -> Metrics {
    let sys = |name| timed("sysctl", &["-n", name], timeout).ok();
    let load = sys("vm.loadavg").unwrap_or_default();
    let mut series = load
        .trim_matches(['{', '}', ' ', '\n'])
        .split_whitespace()
        .map(|v| v.parse().ok());
    let swap = sys("vm.swapusage").and_then(|s| {
        s.split_once("used = ")?
            .1
            .split_once('M')?
            .0
            .trim()
            .parse()
            .ok()
    });
    let free = timed("memory_pressure", &[], timeout).ok().and_then(|s| {
        s.split_once("free percentage:")?
            .1
            .trim()
            .trim_end_matches('%')
            .parse()
            .ok()
    });
    Metrics::from([
        ("free", free),
        ("swap", swap),
        (
            "files",
            sys("kern.num_files").and_then(|v| v.trim().parse().ok()),
        ),
        ("load", series.next().flatten()),
        ("load5", series.next().flatten()),
    ])
}
fn linux() -> Metrics {
    let get = |p| read(Path::new(p), 65536).unwrap_or_default();
    let mem = get("/proc/meminfo");
    let field = |key: &str| {
        mem.lines().find_map(|line| {
            line.strip_prefix(key)?
                .split_whitespace()
                .next()?
                .parse::<f64>()
                .ok()
        })
    };
    let free = field("MemAvailable:")
        .zip(field("MemTotal:"))
        .map(|(a, b)| 100. * a / b);
    let swap = field("SwapTotal:")
        .zip(field("SwapFree:"))
        .map(|(a, b)| (a - b) / 1024.);
    let load = get("/proc/loadavg");
    let mut series = load.split_whitespace().map(|v| v.parse().ok());
    let files = get("/proc/sys/fs/file-nr");
    let mut counts = files.split_whitespace().map(|v| v.parse::<f64>().ok());
    let used = counts
        .next()
        .flatten()
        .zip(counts.next().flatten())
        .map(|(a, b)| a - b);
    Metrics::from([
        ("free", free),
        ("swap", swap),
        ("files", used),
        ("load", series.next().flatten()),
        ("load5", series.next().flatten()),
    ])
}

pub(crate) struct Process<'a> {
    pub pid: &'a str,
    pub parent: &'a str,
    pub rss: f64,
    pub age: u64,
    pub start: String,
    pub name: &'a str,
    pub command: &'a str,
}
fn elapsed(text: &str) -> Option<u64> {
    let (days, time) = text.split_once('-').unwrap_or(("0", text));
    let seconds = time
        .split(':')
        .try_fold(0u64, |n, v| n.checked_mul(60)?.checked_add(v.parse().ok()?))?;
    days.parse::<u64>()
        .ok()?
        .checked_mul(86400)?
        .checked_add(seconds)
}
pub(crate) fn process<'a>(
    line: &'a str,
    commands: &BTreeMap<&str, &'a str>,
) -> Option<Process<'a>> {
    let mut parts = line.split_whitespace();
    let pid = parts.next()?;
    let parent = parts.next()?;
    let rss = parts.next()?.parse().ok()?;
    let age = elapsed(parts.next()?)?;
    let start = parts.by_ref().take(5).collect::<Vec<_>>().join(" ");
    let mut comm = line.trim();
    for _ in 0..9 {
        comm = comm.split_once(char::is_whitespace)?.1.trim_start();
    }
    let name = Path::new(comm).file_name()?.to_str()?;
    let command = commands.get(pid).copied().unwrap_or(comm).trim();
    Some(Process {
        pid,
        parent,
        rss,
        age,
        start,
        name,
        command,
    })
}
