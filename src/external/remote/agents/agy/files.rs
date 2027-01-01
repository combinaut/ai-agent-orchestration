use std::{
    path::Path,
    time::{Duration, Instant},
};

#[cfg(not(target_os = "linux"))]
pub(super) fn lookup(pid: u32, root: &Path, end: Instant) -> Result<Option<String>, ()> {
    use crate::external::remote::tailscale::process;
    lsof(pid, root, end, Instant::now(), process::capture)
}

#[cfg(any(test, not(target_os = "linux")))]
pub(super) fn lsof(
    pid: u32,
    root: &Path,
    end: Instant,
    now: Instant,
    capture: impl FnOnce(std::process::Command, Duration) -> std::io::Result<Vec<u8>>,
) -> Result<Option<String>, ()> {
    let mut cmd = std::process::Command::new(if cfg!(target_os = "macos") {
        "/usr/sbin/lsof"
    } else {
        "/usr/bin/lsof"
    });
    cmd.args(["-nP", "-a", "-p", &pid.to_string(), "-F0pcfn"]);
    let limit = timeout(end, now).ok_or(())?;
    let bytes = capture(cmd, limit).map_err(|_| ())?;
    Ok(identify(&bytes, pid, root))
}

fn timeout(end: Instant, now: Instant) -> Option<Duration> {
    let left = end.checked_duration_since(now)?;
    (!left.is_zero()).then_some(left.min(Duration::from_millis(250)))
}

#[cfg(any(test, not(target_os = "linux")))]
pub(super) fn identify(bytes: &[u8], pid: u32, root: &Path) -> Option<String> {
    let prefix = format!("p{pid}\0cagy\0");
    let body = bytes.strip_prefix(prefix.as_bytes())?;
    let paths = body
        .split(|b| *b == 0)
        .filter_map(|field| field.strip_prefix(b"n"))
        .map(|raw| std::str::from_utf8(raw).ok().map(Path::new));
    unique_lock(paths, root)
}

#[cfg(target_os = "linux")]
pub(super) fn lookup(pid: u32, root: &Path, end: Instant) -> Result<Option<String>, ()> {
    let path = std::path::PathBuf::from(format!("/proc/{pid}"));
    let now = Instant::now();
    let limit = timeout(end, now).ok_or(())?;
    Ok(proc_session(&path, root, now + limit, std::fs::read_link))
}

#[cfg(any(test, target_os = "linux"))]
pub(super) fn proc_session(
    path: &Path,
    root: &Path,
    end: Instant,
    mut read_link: impl FnMut(std::path::PathBuf) -> std::io::Result<std::path::PathBuf>,
) -> Option<String> {
    use std::fs;
    let command = path.join("comm");
    if fs::read(&command).ok()? != b"agy\n" {
        return None;
    }
    let mut remaining: usize = 1024 * 1024;
    let paths = fs::read_dir(path.join("fd")).ok()?.filter_map(|entry| {
        if Instant::now() >= end {
            return Some(None);
        }
        let target = match entry.and_then(|entry| read_link(entry.path())) {
            Ok(target) => target,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => return Some(None),
        };
        let Some(left) = remaining.checked_sub(target.as_os_str().len() + 1) else {
            return Some(None);
        };
        remaining = left;
        Some(Some(target))
    });
    let session = unique_lock(paths, root)?;
    (Instant::now() < end && fs::read(command).ok()? == b"agy\n").then_some(session)
}

fn unique_lock(
    paths: impl Iterator<Item = Option<impl AsRef<Path>>>,
    root: &Path,
) -> Option<String> {
    let folder = root.join("presence");
    let mut found = None;
    for entry in paths {
        let entry = entry?;
        let path = entry.as_ref();
        if path.parent() != Some(folder.as_path())
            || path.extension().is_none_or(|ext| ext != "lock")
        {
            continue;
        }
        let id = path.file_stem()?.to_str()?;
        if found.is_some() || uuid::Uuid::try_parse(id).ok()?.to_string() != id {
            return None;
        }
        found = Some(id.to_owned());
    }
    found
}
