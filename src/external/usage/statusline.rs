use super::{ClaudePaths, collect::acquire, watch};
use crate::external::publish;
use std::{
    env, fs, io,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

pub(crate) const COMMAND: &str = "__usage-refresh";
const STALE: Duration = Duration::from_secs(300);

pub(crate) fn schedule(paths: &ClaudePaths) -> io::Result<()> {
    if env::var("ORCH_HERDR_USAGE_AUTO_REFRESH").is_ok_and(|value| value == "0") {
        return Ok(());
    }
    let dir = paths.usage_dir();
    if claim(&dir)? {
        Command::new(env::current_exe()?)
            .arg(COMMAND)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
    }
    Ok(())
}

fn claim(dir: &Path) -> io::Result<bool> {
    let cache = dir.join("usage-cache.json");
    let attempt = cache.with_extension("attempt");
    if recent(&cache) || recent(&attempt) {
        return Ok(false);
    }
    fs::create_dir_all(dir)?;
    let Some(_lock) = acquire(&cache)? else {
        return Ok(false);
    };
    if recent(&cache) || recent(&attempt) {
        return Ok(false);
    }
    publish::write(&attempt, "")?;
    Ok(true)
}

fn recent(path: &Path) -> bool {
    path.metadata()
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|stamp| stamp.elapsed().is_ok_and(|age| age < STALE))
}

pub(crate) fn run() -> io::Result<u8> {
    rustix::process::setsid()?;
    watch::watch(false, Duration::ZERO, None)
}
